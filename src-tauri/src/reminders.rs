use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::models::utc_now_iso;
use crate::state::AppState;
use crate::windows;

/// Windows: shows the reminder as a toast with the Stash logo at its top left, which the
/// notification plugin cannot set. `false` when it could not, so the plugin shows it instead.
#[cfg(windows)]
fn show_reminder_toast(app: &AppHandle, title: &str, body: &str) -> bool {
    use tauri_winrt_notification::{IconCrop, Sound, Toast};

    // Like the plugin: a build run from target\ has no registered app identity, so Windows
    // would drop the toast; PowerShell's identity shows it during development
    let from_build_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent()
                .map(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
        })
        .unwrap_or(false);
    let app_id = if from_build_dir {
        Toast::POWERSHELL_APP_ID.to_string()
    } else {
        // Its identity may have been removed since start-up (another copy of Stash was
        // uninstalled): checked, and written again if need be, right before it is used
        crate::notify_identity::refresh_notification_identity();
        app.config().identifier.clone()
    };

    let mut toast = Toast::new(&app_id)
        .title(title)
        .text1(body)
        .sound(Some(Sound::Default));
    if let Some(icon) = crate::notify_identity::notification_icon() {
        toast = toast.icon(icon, IconCrop::Square, "Stash");
    }
    toast.show().is_ok()
}

#[cfg(not(windows))]
fn show_reminder_toast(_app: &AppHandle, _title: &str, _body: &str) -> bool {
    false
}

/// The first check comes a little after start-up, once the app's windows are up.
const FIRST_CHECK: Duration = Duration::from_secs(15);
/// The longest wait between two checks. Changes made in Stash, through the MCP server or by a
/// sync wake the loop at once (they all end in `windows::emit_*`); this covers what sends no
/// wake-up: a clock change, or the computer waking from sleep.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// The shortest one: a reminder whose time has come by the clock but not yet by the
/// database's text comparison is checked again a second later, never in a busy loop.
const SHORTEST_WAIT: Duration = Duration::from_secs(1);

/// Set when notes change (a reminder may have been set, moved or cleared).
fn wake() -> &'static (Mutex<bool>, Condvar) {
    static WAKE: std::sync::OnceLock<(Mutex<bool>, Condvar)> = std::sync::OnceLock::new();
    WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

/// Notes changed: the reminder loop works out its next wait again.
pub fn notes_changed() {
    let (lock, cvar) = wake();
    *lock.lock().unwrap_or_else(|p| p.into_inner()) = true;
    cvar.notify_one();
}

/// Waits `wait`, or less if notes change meanwhile.
fn sleep_unless_changed(wait: Duration) {
    let (lock, cvar) = wake();
    let mut changed = lock.lock().unwrap_or_else(|p| p.into_inner());
    if !*changed {
        changed = cvar
            .wait_timeout(changed, wait)
            .unwrap_or_else(|p| p.into_inner())
            .0;
    }
    *changed = false;
}

/// How long until the next reminder comes due, within `SHORTEST_WAIT`..`LONGEST_WAIT`.
fn until_next_reminder(state: &AppState) -> Duration {
    let next = state
        .db
        .next_reminder_at()
        .ok()
        .flatten()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(&at).ok());
    let Some(next) = next else {
        return LONGEST_WAIT;
    };
    let until = next.with_timezone(&chrono::Utc) - chrono::Utc::now();
    until
        .to_std()
        .unwrap_or(Duration::ZERO)
        .clamp(SHORTEST_WAIT, LONGEST_WAIT)
}

/// Shows reminders as they come due. The loop sleeps until the next one (at most a minute),
/// and wakes early when notes change, instead of checking every few seconds all day.
pub fn start_reminder_loop(app: AppHandle) {
    std::thread::spawn(move || {
        let mut first = true;
        loop {
            let wait = if std::mem::take(&mut first) {
                FIRST_CHECK
            } else {
                match app.try_state::<AppState>() {
                    Some(state) => until_next_reminder(&state),
                    None => LONGEST_WAIT,
                }
            };
            sleep_unless_changed(wait);

            let state = app.state::<AppState>();
            if state.is_exiting.load(Ordering::Relaxed) {
                break;
            }

            let now_iso = utc_now_iso();
            let due = match state.db.due_reminders(&now_iso) {
                Ok(items) => items,
                Err(_) => continue,
            };

            for (note_id, title) in due {
                let _ = state.db.mark_reminder_notified(&note_id);

                let is_en = state.db.get_app_locale() == "en";
                let display_title = match (title.trim().is_empty(), is_en) {
                    (true, true) => "Stash Reminder".to_string(),
                    (true, false) => "Stash Hatırlatıcı".to_string(),
                    (false, true) => format!("Reminder: {}", title.trim()),
                    (false, false) => format!("Hatırlatıcı: {}", title.trim()),
                };
                let body = if is_en {
                    "It's time for your sticky note reminder."
                } else {
                    "Yapışkan notunun hatırlatma zamanı geldi."
                };

                if !show_reminder_toast(&app, &display_title, body) {
                    let _ = app
                        .notification()
                        .builder()
                        .title(&display_title)
                        .body(body)
                        .show();
                }

                if let Ok(Some(mut note)) = state.db.get_note(&note_id) {
                    note.window.is_open = true;
                    let _ = state.db.set_window_open(&note_id, true);
                    // In front, but without the focus: the user may be typing in another program
                    windows::show_next_quietly(&windows::note_window_label(&note_id));
                    let _ = windows::open_note_window(&app, &note);
                    windows::emit_note_updated(&app, &note);
                }
                // Ask the note to expand (or open out of its edge tab), come to the front and
                // flash. A window created just now may miss this; it checks on load instead.
                let _ = app.emit_to(
                    windows::note_window_label(&note_id),
                    "note:reminder-due",
                    (),
                );
            }
        }
    });
}
