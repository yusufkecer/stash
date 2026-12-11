//! Two-way sync of the notes with a private GitHub repo.
//!
//! - `model`: a note as kept in the repo (content only, no window state)
//! - `merge`: the three-way merge of a note changed on both sides
//! - `engine`: one sync cycle, against the `LocalStore` / `RemoteStore` traits
//! - `github`: the repo through GitHub's REST API; `auth`: the device-flow sign-in
//! - `mirror`: the Markdown copies written for reading on GitHub
//!
//! This file ties it to the app: settings, the notes database as the local store, and a
//! background thread that syncs shortly after start, every few minutes, a little after
//! notes change, and when asked to.

pub mod auth;
pub mod commands;
pub mod engine;
pub mod github;
pub mod merge;
pub mod mirror;
pub mod model;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::backups;
use crate::models::NoteRecord;
use crate::models::utc_now_iso;
use crate::state::AppState;
use engine::{Base, CycleReport, LocalStore, SyncError};
use model::{is_safe_id, SyncNote};

const KEY_ENABLED: &str = "sync_enabled";
const KEY_REPO: &str = "sync_repo";
const KEY_INTERVAL: &str = "sync_interval_min";
const KEY_DEVICE_NAME: &str = "sync_device_name";
const KEY_ACCOUNT: &str = "sync_account";
const KEY_LAST_OK: &str = "sync_last_ok";
const KEY_LAST_ERROR: &str = "sync_last_error";
const KEY_LAST_HEAD: &str = "sync_last_head";

const DEFAULT_INTERVAL_MIN: u64 = 5;
/// A sync follows a change to the notes once they have been still this long.
const AFTER_CHANGE: Duration = Duration::from_secs(20);
const FIRST_SYNC: Duration = Duration::from_secs(5);
/// At sign-in the network (Wi-Fi, VPN) is often not up yet: a sync that early fails, shows
/// an error and then waits out the backoff. Editing a note or "sync now" still syncs sooner.
const FIRST_SYNC_AT_SIGN_IN: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncSummary {
    pub pushed: usize,
    pub pulled: usize,
    pub removed_here: usize,
    pub conflicts: usize,
    pub deferred: usize,
    pub skipped_large: Vec<String>,
    pub unreadable: Vec<String>,
}

/// What the Hub shows about sync.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncStatus {
    /// This build can sign in to GitHub (an OAuth app id is built in).
    pub available: bool,
    pub signed_in: bool,
    pub account: Option<String>,
    pub repo: Option<String>,
    pub enabled: bool,
    pub device_name: String,
    pub interval_min: u64,
    pub running: bool,
    pub last_ok: Option<String>,
    pub last_error: Option<String>,
    pub last_summary: Option<SyncSummary>,
}

#[derive(Default)]
struct Wake {
    now: bool,
    changed_at: Option<Instant>,
}

/// The sync thread's mailbox and the state of a sign-in in progress.
#[derive(Default)]
pub struct SyncRuntime {
    wake: (Mutex<Wake>, Condvar),
    running: AtomicBool,
    /// Held for a whole cycle, and while the repo is switched (so a cycle still running
    /// against the old repo cannot write its sync state after the switch)
    cycle: Mutex<()>,
    /// The repo's last known head, kept between cycles: an unchanged repo is not re-read
    repo_cache: Mutex<Option<github::RepoCache>>,
    login: Mutex<Option<auth::DeviceCode>>,
    last_summary: Mutex<Option<SyncSummary>>,
}

impl SyncRuntime {
    /// Held for a whole cycle; anything that changes which repo is synced takes it too.
    pub(crate) fn lock_cycle(&self) -> std::sync::MutexGuard<'_, ()> {
        self.cycle.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn setting(state: &AppState, key: &str) -> Option<String> {
    state
        .db
        .get_setting(key)
        .ok()
        .flatten()
        .filter(|value| !value.trim().is_empty())
}

fn set_setting(state: &AppState, key: &str, value: Option<&str>) {
    let _ = state.db.set_setting(key, value.unwrap_or(""));
}

fn device_name(state: &AppState) -> String {
    setting(state, KEY_DEVICE_NAME)
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "PC".to_string())
}

fn interval(state: &AppState) -> Duration {
    let minutes = setting(state, KEY_INTERVAL)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_INTERVAL_MIN)
        .clamp(1, 120);
    Duration::from_secs(minutes * 60)
}

fn is_enabled(state: &AppState) -> bool {
    setting(state, KEY_ENABLED).as_deref() == Some("1") && setting(state, KEY_REPO).is_some()
}

pub fn status(app: &AppHandle) -> SyncStatus {
    let Some(state) = app.try_state::<AppState>() else {
        return SyncStatus::default();
    };
    let runtime = app.try_state::<SyncRuntime>();
    SyncStatus {
        available: auth::client_id().is_some(),
        signed_in: auth::load_token().is_some(),
        account: setting(&state, KEY_ACCOUNT),
        repo: setting(&state, KEY_REPO),
        enabled: setting(&state, KEY_ENABLED).as_deref() == Some("1"),
        device_name: device_name(&state),
        interval_min: interval(&state).as_secs() / 60,
        running: runtime
            .as_ref()
            .map(|rt| rt.running.load(Ordering::SeqCst))
            .unwrap_or(false),
        last_ok: setting(&state, KEY_LAST_OK),
        last_error: setting(&state, KEY_LAST_ERROR),
        last_summary: runtime.and_then(|rt| {
            let summary = rt
                .last_summary
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            summary
        }),
    }
}

pub fn emit_status(app: &AppHandle) {
    let _ = app.emit("sync:status", status(app));
}

/// The notes changed: sync once they have been still for a little while.
pub fn notes_changed(app: &AppHandle) {
    // The sync thread showing the notes it just took from the repo: nothing new to send
    if SHOWING_PULLED_NOTES.with(|showing| showing.get()) {
        return;
    }
    if let Some(runtime) = app.try_state::<SyncRuntime>() {
        let (lock, cvar) = &runtime.wake;
        lock.lock().unwrap_or_else(|p| p.into_inner()).changed_at = Some(Instant::now());
        cvar.notify_one();
    }
}

/// Sync now ("Şimdi senkronize et").
pub fn request_now(app: &AppHandle) {
    if let Some(runtime) = app.try_state::<SyncRuntime>() {
        let (lock, cvar) = &runtime.wake;
        lock.lock().unwrap_or_else(|p| p.into_inner()).now = true;
        cvar.notify_one();
    }
}

/// The notes database as the sync's local side.
struct DbLocal<'a> {
    state: &'a AppState,
    /// This cycle's backup: the notes it was about to delete or merge, as they were
    backed_up: Vec<NoteRecord>,
    backup_name: Option<String>,
}

impl<'a> DbLocal<'a> {
    fn new(state: &'a AppState) -> DbLocal<'a> {
        DbLocal { state, backed_up: Vec::new(), backup_name: None }
    }
}

impl LocalStore for DbLocal<'_> {
    fn notes(&mut self) -> Result<Vec<SyncNote>, String> {
        let dir = &self.state.attachments_dir;
        Ok(self
            .state
            .db
            .list_notes()?
            .iter()
            .map(|note| SyncNote::from_record(note, dir))
            .collect())
    }

    fn bases(&mut self) -> Result<HashMap<String, Base>, String> {
        Ok(self
            .state
            .db
            .sync_bases()?
            .into_iter()
            .map(|(id, (json, blob_sha))| (id, Base { json, blob_sha }))
            .collect())
    }

    fn set_base(&mut self, id: &str, base: Option<&Base>) -> Result<(), String> {
        self.state
            .db
            .set_sync_base(id, base.map(|b| (b.json.as_str(), b.blob_sha.as_str())))
    }

    fn is_busy(&mut self, id: &str) -> bool {
        self.state.is_typing(id)
    }

    fn back_up(&mut self, id: &str) -> Result<(), String> {
        // The version before this cycle's first change to it is the one worth keeping
        if self.backed_up.iter().any(|note| note.id == id) {
            return Ok(());
        }
        let Some(note) = self.state.db.get_note(id)? else {
            return Ok(());
        };
        self.backed_up.push(note);
        // On disk before the change is made; one file per cycle, rewritten as it grows
        let name = backups::write_sync_backup(
            &self.state.backups_dir,
            &self.backed_up,
            self.backup_name.as_deref(),
        )?;
        self.backup_name = Some(name);
        Ok(())
    }

    fn apply(&mut self, note: &SyncNote, expected: Option<&str>) -> Result<bool, String> {
        let dir = &self.state.attachments_dir;
        // Checked as close to the write as possible: typing or a save since the cycle
        // read this note means it is merged again next cycle instead of overwritten
        if self.state.is_typing(&note.id) {
            return Ok(false);
        }
        // Taken before the read: any save after it makes the final write step aside
        let fingerprint = self.state.db.note_fingerprint(&note.id)?;
        let existing = self.state.db.get_note(&note.id)?;
        let current = existing
            .as_ref()
            .map(|record| SyncNote::from_record(record, dir).to_canonical_json());
        if current.as_deref() != expected {
            return Ok(false);
        }
        let mut record = note.to_record(existing.as_ref(), dir, &crate::models::utc_now_iso());
        // Tab ids are unique across all notes: one already used by another note here (a
        // note copied by hand in the repo) gets a fresh id instead of failing the write
        for tab in &mut record.tabs {
            let owner = self.state.db.tab_note_id(&tab.id)?;
            if owner.is_some_and(|owner| owner != note.id) {
                let fresh = uuid::Uuid::new_v4().to_string();
                if record.active_tab_id == tab.id {
                    record.active_tab_id = fresh.clone();
                }
                tab.id = fresh;
            }
        }
        if self.state.is_typing(&note.id) {
            return Ok(false);
        }
        self.state.db.upsert_note_if_unchanged(&record, fingerprint)
    }

    fn remove(&mut self, id: &str, expected: &str) -> Result<bool, String> {
        if self.state.is_typing(id) {
            return Ok(false);
        }
        let Some(fingerprint) = self.state.db.note_fingerprint(id)? else {
            return Ok(false);
        };
        let current = self
            .state
            .db
            .get_note(id)?
            .map(|record| SyncNote::from_record(&record, &self.state.attachments_dir).to_canonical_json());
        if current.as_deref() != Some(expected) {
            return Ok(false);
        }
        self.state.db.delete_note_if_unchanged(id, fingerprint)
    }

    fn read_attachment(&mut self, name: &str) -> Option<Vec<u8>> {
        if !is_safe_id(name) {
            return None;
        }
        std::fs::read(self.state.attachments_dir.join(name)).ok()
    }

    fn has_attachment(&mut self, name: &str) -> bool {
        is_safe_id(name) && self.state.attachments_dir.join(name).is_file()
    }

    fn write_attachment(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if !is_safe_id(name) {
            return Err(format!("Refused attachment name {name}"));
        }
        let dir = &self.state.attachments_dir;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let temp = dir.join(format!("{name}.sync-part"));
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, dir.join(name)).map_err(|e| e.to_string())
    }

    fn last_head(&mut self) -> Option<String> {
        setting(self.state, KEY_LAST_HEAD)
    }

    fn set_last_head(&mut self, commit: &str) {
        set_setting(self.state, KEY_LAST_HEAD, Some(commit));
    }
}

fn summary_of(report: &CycleReport) -> SyncSummary {
    SyncSummary {
        pushed: report.pushed,
        pulled: report.pulled,
        removed_here: report.removed_here,
        conflicts: report.conflicts,
        deferred: report.deferred,
        skipped_large: report.skipped_large.clone(),
        unreadable: report.unreadable.clone(),
    }
}

fn error_text(error: &SyncError) -> String {
    match error {
        SyncError::Unauthorized => "GitHub oturumu geçersiz: yeniden giriş yap".to_string(),
        SyncError::NewerFormat => "Repo daha yeni bir Stash ile yazılmış: Stash'i güncelle".to_string(),
        SyncError::Network(_) => "GitHub'a ulaşılamadı".to_string(),
        SyncError::Moved => "Repo senkron sırasında değişti, sonra yeniden denenecek".to_string(),
        SyncError::Other(message) => message.clone(),
    }
}

/// Runs one cycle now, if sync is on. With `only_if_local_changes`, only if something
/// synced changed here since the last sync (checked without asking GitHub). `Ok(None)`:
/// there was nothing to run.
pub fn run_once(
    app: &AppHandle,
    only_if_local_changes: bool,
) -> Result<Option<CycleReport>, SyncError> {
    let (Some(state), Some(runtime)) = (app.try_state::<AppState>(), app.try_state::<SyncRuntime>())
    else {
        return Ok(None);
    };
    // Waits only while the repo is being switched (cycles run on this one thread)
    let _cycle = runtime.lock_cycle();
    if !is_enabled(&state) {
        return Ok(None);
    }
    let Some(repo) = setting(&state, KEY_REPO) else {
        return Ok(None);
    };
    // A failed read here is not taken as "nothing changed": the full cycle reports it
    if only_if_local_changes
        && matches!(engine::has_local_changes(&mut DbLocal::new(state.inner())), Ok(false))
    {
        return Ok(None);
    }
    let Some(token) = auth::load_token() else {
        set_setting(&state, KEY_LAST_ERROR, Some(&error_text(&SyncError::Unauthorized)));
        emit_status(app);
        return Err(SyncError::Unauthorized);
    };

    runtime.running.store(true, Ordering::SeqCst);
    emit_status(app);

    let cache = runtime.repo_cache.lock().unwrap_or_else(|p| p.into_inner()).take();
    let mut remote = github::GitHubRepo::new(github::GitHub::new(token), &repo, cache);
    let mut local = DbLocal::new(state.inner());
    let now = utc_now_iso();
    let device = device_name(&state);
    let mut new_id = || uuid::Uuid::new_v4().to_string();
    let result = engine::run_cycle(&mut local, &mut remote, &device, &now, &mut new_id);

    runtime.running.store(false, Ordering::SeqCst);
    *runtime.repo_cache.lock().unwrap_or_else(|p| p.into_inner()) = Some(remote.cache());
    match &result {
        Ok(report) => {
            set_setting(&state, KEY_LAST_OK, Some(&now));
            set_setting(&state, KEY_LAST_ERROR, None);
            *runtime.last_summary.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(summary_of(report));
            let mut touched = report.changed_here.clone();
            touched.extend(report.removed_ids.iter().cloned());
            if !touched.is_empty() {
                SHOWING_PULLED_NOTES.with(|showing| showing.set(true));
                crate::mcp::bridge::refresh_notes(app, &touched);
                SHOWING_PULLED_NOTES.with(|showing| showing.set(false));
            }
        }
        Err(error) => {
            // The token was revoked or expired: dropped, so the Hub offers to sign in
            // again (the repo and the other settings stay)
            if matches!(error, SyncError::Unauthorized) {
                auth::forget_token();
            }
            set_setting(&state, KEY_LAST_ERROR, Some(&error_text(error)));
        }
    }
    emit_status(app);
    result.map(Some)
}

/// How long to wait after failures in a row before trying again on the timer.
fn backoff(failures: u32) -> Duration {
    Duration::from_secs(match failures {
        0 => 0,
        1 => 60,
        2 => 120,
        3 => 300,
        _ => 900,
    })
}

thread_local! {
    /// Set on the sync thread while it refreshes the windows of the notes it changed: the
    /// "notes changed" signal that sends is the sync's own, not an edit to sync.
    static SHOWING_PULLED_NOTES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What woke the sync thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// "Şimdi senkronize et"
    Asked,
    Timer,
    /// Notes changed here a little while ago
    Change,
}

/// The sync thread: started with the app, stops when the app quits.
pub fn start_sync_loop(app: AppHandle) {
    std::thread::spawn(move || {
        let first = if crate::started_at_sign_in() {
            FIRST_SYNC_AT_SIGN_IN
        } else {
            FIRST_SYNC
        };
        let mut next_timer = Instant::now() + first;
        let mut failures: u32 = 0;
        let mut retry_after: Option<Instant> = None;
        // A note change that came in during the wait after failures
        let mut change_held = false;
        loop {
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            if state.is_exiting.load(Ordering::Relaxed) {
                return;
            }
            let Some(runtime) = app.try_state::<SyncRuntime>() else {
                return;
            };

            let trigger = {
                let (lock, cvar) = &runtime.wake;
                let mut wake = lock.lock().unwrap_or_else(|p| p.into_inner());
                let now = Instant::now();
                let settled = wake.changed_at.is_some_and(|at| now >= at + AFTER_CHANGE);
                // A change held back by the wait after failures goes out once it is over
                let held_change_due = change_held && retry_after.map_or(true, |at| now >= at);
                if wake.now || settled || held_change_due || now >= next_timer {
                    let trigger = if wake.now {
                        Trigger::Asked
                    } else if now >= next_timer {
                        Trigger::Timer
                    } else {
                        Trigger::Change
                    };
                    wake.now = false;
                    if settled {
                        wake.changed_at = None;
                    }
                    Some(trigger)
                } else {
                    // Asleep until the next thing due (every change and "sync now" wakes it
                    // early): checking every second kept a thread waking for nothing all day,
                    // with sync off too
                    let mut due = next_timer;
                    if let Some(at) = wake.changed_at {
                        due = due.min(at + AFTER_CHANGE);
                    }
                    if let (true, Some(at)) = (change_held, retry_after) {
                        due = due.min(at);
                    }
                    let _ = cvar.wait_timeout(wake, due.saturating_duration_since(now));
                    None
                }
            };
            let Some(trigger) = trigger else {
                continue;
            };
            // After failures the timer and note changes wait a while; asking does not
            if trigger != Trigger::Asked && retry_after.is_some_and(|at| Instant::now() < at) {
                match trigger {
                    Trigger::Timer => next_timer = Instant::now() + interval(&state),
                    // Kept, not dropped: otherwise it would wait for the next timer, up to
                    // the whole interval after the failures are over
                    Trigger::Change => change_held = true,
                    Trigger::Asked => {}
                }
                continue;
            }
            // Every cycle below covers a held change too (a full one, or the change's own)
            change_held = false;
            // A change only reaches GitHub if it changed something synced (opening, closing,
            // folding or moving a note does not): the repo is then checked on the timer
            let result = run_once(&app, trigger == Trigger::Change);
            if trigger != Trigger::Change || !matches!(result, Ok(None)) {
                next_timer = Instant::now() + interval(&state);
            }
            match result {
                Ok(Some(_)) => {
                    failures = 0;
                    retry_after = None;
                }
                Ok(None) => {}
                Err(_) => {
                    failures = failures.saturating_add(1);
                    retry_after = Some(Instant::now() + backoff(failures));
                }
            }
        }
    });
}
