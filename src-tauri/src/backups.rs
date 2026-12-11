use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::Utc;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::attachments;
use crate::db::Database;
use crate::models::NoteRecord;
use crate::state::AppState;

pub const MAX_DAILY_BACKUPS: usize = 7;
/// Backups taken automatically before a destructive change from the MCP server: the most
/// recent ones are kept. Backups made on request are never pruned.
pub const MAX_SAFETY_BACKUPS: usize = 20;
/// Backups taken by GitHub sync, each holding only the notes a sync was about to delete
/// or replace with a merge. Kept apart from the safety backups, so syncing never pushes
/// those out.
pub const MAX_SYNC_BACKUPS: usize = 30;

const DAILY_PREFIX: &str = "stash-backup-";
const MANUAL_PREFIX: &str = "stash-manual-";
const SAFETY_PREFIX: &str = "stash-safety-";
const SYNC_PREFIX: &str = "stash-sync-";

static BACKUP_LOCK: Mutex<()> = Mutex::new(());

fn backup_filename_for_date(date_ymd: &str) -> String {
    format!("{DAILY_PREFIX}{date_ymd}.json")
}

/// What made a backup; each kind has its own file name prefix, so the daily pruning
/// (which only looks at daily backups) never removes the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupKind {
    Daily,
    /// Asked for (the MCP `create_backup` tool)
    Manual,
    /// Taken right before a destructive change
    Safety,
    /// Taken by GitHub sync before it changes notes here
    Sync,
}

impl BackupKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BackupKind::Daily => "daily",
            BackupKind::Manual => "manual",
            BackupKind::Safety => "safety",
            BackupKind::Sync => "sync",
        }
    }

    fn of_file(name: &str) -> Option<Self> {
        if !name.ends_with(".json") {
            return None;
        }
        if name.starts_with(DAILY_PREFIX) {
            Some(BackupKind::Daily)
        } else if name.starts_with(MANUAL_PREFIX) {
            Some(BackupKind::Manual)
        } else if name.starts_with(SAFETY_PREFIX) {
            Some(BackupKind::Safety)
        } else if name.starts_with(SYNC_PREFIX) {
            Some(BackupKind::Sync)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BackupInfo {
    pub name: String,
    pub kind: &'static str,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub name: String,
    pub path: PathBuf,
    pub note_count: usize,
}

fn write_atomic(dir: &Path, target: &Path, payload: &str) -> Result<(), String> {
    let tmp = dir.join(format!(".stash-backup-{}.tmp", Uuid::new_v4()));
    std::fs::write(&tmp, payload).map_err(|e| format!("Failed to write backup: {e}"))?;
    std::fs::rename(&tmp, target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Failed to move backup file into place: {e}")
    })
}

/// Writes a backup of every note, the trash included (so a note deleted for good can be
/// brought back from it), named by kind and time. `label` says why (`before-delete`).
/// Safety backups beyond `MAX_SAFETY_BACKUPS` are pruned, oldest first.
pub fn write_snapshot(
    db: &Database,
    backups_dir: &Path,
    kind: BackupKind,
    label: &str,
) -> Result<Snapshot, String> {
    let prefix = match kind {
        BackupKind::Daily => return Err("Daily backups are written by the backup loop".to_string()),
        BackupKind::Manual => MANUAL_PREFIX,
        BackupKind::Safety => SAFETY_PREFIX,
        BackupKind::Sync => SYNC_PREFIX,
    };
    let _guard = BACKUP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    std::fs::create_dir_all(backups_dir)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;

    let notes = db.list_notes()?;
    let payload = serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?;
    let name = new_backup_name(backups_dir, prefix, label);
    let target = backups_dir.join(&name);
    write_atomic(backups_dir, &target, &payload)?;

    match kind {
        BackupKind::Safety => prune_by_prefix(backups_dir, SAFETY_PREFIX, MAX_SAFETY_BACKUPS),
        BackupKind::Sync => prune_by_prefix(backups_dir, SYNC_PREFIX, MAX_SYNC_BACKUPS),
        BackupKind::Daily | BackupKind::Manual => {}
    }
    Ok(Snapshot {
        name,
        path: target,
        note_count: notes.len(),
    })
}

/// A file name for a new backup of this kind, never one already in the folder.
fn new_backup_name(backups_dir: &Path, prefix: &str, label: &str) -> String {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
    let label: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect();
    let mut name = if label.is_empty() {
        format!("{prefix}{stamp}.json")
    } else {
        format!("{prefix}{stamp}-{label}.json")
    };
    // Two in the same millisecond: never overwrite one
    let mut n = 1;
    while backups_dir.join(&name).exists() {
        n += 1;
        name = format!("{prefix}{stamp}-{n}.json");
    }
    name
}

/// A sync backup holding only `notes` (the ones a sync cycle is about to delete or
/// replace with a merge). Without `name` a new backup is made; with it, that backup is
/// rewritten (one cycle keeps adding to its own). Returns the file name.
pub fn write_sync_backup(
    backups_dir: &Path,
    notes: &[NoteRecord],
    name: Option<&str>,
) -> Result<String, String> {
    let _guard = BACKUP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    std::fs::create_dir_all(backups_dir)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;
    let payload = serde_json::to_string_pretty(notes).map_err(|e| e.to_string())?;
    let name = match name {
        Some(name) => name.to_string(),
        None => new_backup_name(backups_dir, SYNC_PREFIX, ""),
    };
    write_atomic(backups_dir, &backups_dir.join(&name), &payload)?;
    prune_by_prefix(backups_dir, SYNC_PREFIX, MAX_SYNC_BACKUPS);
    Ok(name)
}

/// Every backup in the folder, newest first.
pub fn list_backups(backups_dir: &Path) -> Result<Vec<BackupInfo>, String> {
    let entries = match std::fs::read_dir(backups_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Failed to read backups directory: {e}")),
    };
    let mut list: Vec<(std::time::SystemTime, BackupInfo)> = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(kind) = BackupKind::of_file(&name) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().ok();
        list.push((
            modified.unwrap_or(std::time::UNIX_EPOCH),
            BackupInfo {
                name,
                kind: kind.as_str(),
                size_bytes: meta.len(),
                modified_at: modified.map(|t| {
                    chrono::DateTime::<Utc>::from(t)
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                }),
            },
        ));
    }
    list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.name.cmp(&a.1.name)));
    Ok(list.into_iter().map(|(_, info)| info).collect())
}

/// Reads the notes of one backup, by its file name (never a path).
pub fn read_backup(backups_dir: &Path, name: &str) -> Result<Vec<NoteRecord>, String> {
    let name = name.trim();
    if name.contains(['/', '\\', ':']) || name.contains("..") || BackupKind::of_file(name).is_none() {
        return Err(format!(
            "Unknown backup \"{name}\": use a file name from list_backups"
        ));
    }
    let path = backups_dir.join(name);
    let json = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read backup \"{name}\": {e}"))?;
    serde_json::from_str(&json).map_err(|e| format!("Backup \"{name}\" is not a Stash backup: {e}"))
}

/// Writes an atomic daily JSON backup of all non-deleted notes if today's backup
/// doesn't already exist, then prunes older backups keeping the most recent 7 days.
pub fn run_daily_backup_for_date(
    db: &Database,
    backups_dir: &Path,
    date_ymd: &str,
) -> Result<Option<PathBuf>, String> {
    let _guard = BACKUP_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    std::fs::create_dir_all(backups_dir)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;

    let target = backups_dir.join(backup_filename_for_date(date_ymd));
    if target.exists() {
        prune_old_backups(backups_dir, MAX_DAILY_BACKUPS);
        return Ok(None);
    }

    let notes: Vec<_> = db
        .list_notes()?
        .into_iter()
        .filter(|n| n.deleted_at.is_none())
        .collect();

    if notes.is_empty() {
        return Ok(None);
    }

    let payload = serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?;
    write_atomic(backups_dir, &target, &payload)?;

    prune_old_backups(backups_dir, MAX_DAILY_BACKUPS);
    Ok(Some(target))
}

pub fn run_daily_backup(db: &Database, backups_dir: &Path) -> Result<Option<PathBuf>, String> {
    let today = Utc::now().format("%Y-%m-%d").to_string();
    run_daily_backup_for_date(db, backups_dir, &today)
}

fn prune_old_backups(backups_dir: &Path, keep: usize) {
    prune_by_prefix(backups_dir, DAILY_PREFIX, keep);
}

/// Keeps the newest `keep` backups whose name starts with `prefix` (names carry the
/// date, so name order is time order).
fn prune_by_prefix(backups_dir: &Path, prefix: &str, keep: usize) {
    let Ok(entries) = std::fs::read_dir(backups_dir) else {
        return;
    };

    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with(prefix) && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();

    // Filenames contain ISO YYYY-MM-DD, so lexicographical order == chronological order
    files.sort();

    if files.len() > keep {
        let remove_count = files.len() - keep;
        for old in files.into_iter().take(remove_count) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Runs automatic daily backups quietly in the background (shortly after launch, a minute after sign-in, and every 12h).
pub fn start_backup_loop(app: AppHandle) {
    std::thread::spawn(move || {
        // At sign-in the disk is busy with every other startup app: the daily backup and the
        // attachment clean-up can wait a minute
        let first = if crate::started_at_sign_in() { 60 } else { 3 };
        std::thread::sleep(Duration::from_secs(first));
        loop {
            if let Some(state) = app.try_state::<AppState>() {
                if let Err(err) = run_daily_backup(&state.db, &state.backups_dir) {
                    eprintln!("Automatic backup failed: {err}");
                }
                let _ = attachments::cleanup_orphan_attachments(&state.db, &state.attachments_dir);
            }
            std::thread::sleep(Duration::from_secs(12 * 60 * 60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{utc_now_iso, NoteRecord, NoteTab, NoteWindowState};

    fn sample_note() -> NoteRecord {
        let now = utc_now_iso();
        let note_id = Uuid::new_v4().to_string();
        let tab_id = Uuid::new_v4().to_string();
        NoteRecord {
            id: note_id.clone(),
            title: "Yedek Testi".to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec!["test".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            reminder_notified: false,
            active_tab_id: tab_id.clone(),
            tabs: vec![NoteTab {
                id: tab_id,
                note_id,
                title: "Sayfa 1".to_string(),
                content: "<p>Merhaba</p>".to_string(),
                plain_text: "Merhaba".to_string(),
                position: 0,
                updated_at: now.clone(),
            }],
            created_at: now.clone(),
            updated_at: now,
            window: NoteWindowState {
                x: 100.0,
                y: 100.0,
                width: 340.0,
                height: 360.0,
                is_pinned: false,
                is_open: true,
                is_collapsed: false,
                is_locked: false,
                keep_open: false,
                is_obscured: false,
                dock_side: None,
                opacity: 0.94,
                font_scale: 1.0,
                pre_collapse_height: None,
                pre_dock_bounds: None,
            },
        }
    }

    #[test]
    fn creates_idempotent_daily_backup_and_prunes_beyond_seven_days() {
        let db_path = std::env::temp_dir().join(format!("stash-bak-db-{}.sqlite", Uuid::new_v4()));
        let bak_dir = std::env::temp_dir().join(format!("stash-bak-dir-{}", Uuid::new_v4()));
        let db = Database::init(&db_path).expect("init db");
        db.upsert_note(&sample_note()).expect("insert note");

        // Create 9 distinct daily backups -> only the latest 7 should remain
        for day in 1..=9 {
            let date = format!("2026-12-{day:02}");
            let created = run_daily_backup_for_date(&db, &bak_dir, &date).expect("backup day");
            assert!(created.is_some());
        }

        // Running again for day 9 is idempotent
        let dup = run_daily_backup_for_date(&db, &bak_dir, "2026-12-09").expect("idempotent");
        assert!(dup.is_none());

        let mut remaining: Vec<String> = std::fs::read_dir(&bak_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        remaining.sort();

        assert_eq!(remaining.len(), 7);
        assert_eq!(remaining.first().unwrap(), "stash-backup-2026-12-03.json");
        assert_eq!(remaining.last().unwrap(), "stash-backup-2026-12-09.json");

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&bak_dir);
    }

    #[test]
    fn a_sync_backup_holds_only_its_notes_and_grows_within_one_cycle() {
        let bak_dir = std::env::temp_dir().join(format!("stash-bak-dir-{}", Uuid::new_v4()));
        let first = sample_note();
        let second = sample_note();

        let name = write_sync_backup(&bak_dir, std::slice::from_ref(&first), None).unwrap();
        assert!(name.starts_with("stash-sync-"));
        let again =
            write_sync_backup(&bak_dir, &[first.clone(), second.clone()], Some(&name)).unwrap();
        assert_eq!(again, name);

        let kept = read_backup(&bak_dir, &name).unwrap();
        let ids: Vec<&str> = kept.iter().map(|note| note.id.as_str()).collect();
        assert_eq!(ids, vec![first.id.as_str(), second.id.as_str()]);
        let listed = list_backups(&bak_dir).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].kind, "sync");

        // Only the most recent ones are kept
        for _ in 0..MAX_SYNC_BACKUPS + 3 {
            write_sync_backup(&bak_dir, std::slice::from_ref(&first), None).unwrap();
        }
        assert_eq!(list_backups(&bak_dir).unwrap().len(), MAX_SYNC_BACKUPS);

        let _ = std::fs::remove_dir_all(&bak_dir);
    }

    #[test]
    fn manual_and_safety_backups_survive_daily_pruning_and_include_the_trash() {
        let db_path = std::env::temp_dir().join(format!("stash-bak-db-{}.sqlite", Uuid::new_v4()));
        let bak_dir = std::env::temp_dir().join(format!("stash-bak-dir-{}", Uuid::new_v4()));
        let db = Database::init(&db_path).expect("init db");
        db.upsert_note(&sample_note()).unwrap();
        let mut trashed = sample_note();
        trashed.deleted_at = Some(utc_now_iso());
        db.upsert_note(&trashed).unwrap();

        let manual = write_snapshot(&db, &bak_dir, BackupKind::Manual, "").unwrap();
        assert!(manual.name.starts_with("stash-manual-"));
        assert_eq!(manual.note_count, 2);
        for day in 1..=9 {
            run_daily_backup_for_date(&db, &bak_dir, &format!("2026-12-{day:02}")).unwrap();
        }
        let list = list_backups(&bak_dir).unwrap();
        assert_eq!(list.iter().filter(|b| b.kind == "daily").count(), MAX_DAILY_BACKUPS);
        assert!(list.iter().any(|b| b.name == manual.name && b.kind == "manual"));

        // The trashed note is in it, so it can come back after a permanent delete
        let notes = read_backup(&bak_dir, &manual.name).unwrap();
        assert!(notes.iter().any(|n| n.id == trashed.id));

        // Safety backups keep only the newest few
        for _ in 0..(MAX_SAFETY_BACKUPS + 3) {
            write_snapshot(&db, &bak_dir, BackupKind::Safety, "before-delete").unwrap();
        }
        let safety = list_backups(&bak_dir)
            .unwrap()
            .into_iter()
            .filter(|b| b.kind == "safety")
            .count();
        assert_eq!(safety, MAX_SAFETY_BACKUPS);

        // Only file names from the folder are read
        assert!(read_backup(&bak_dir, "../stash.db").is_err());
        assert!(read_backup(&bak_dir, "C:\\Windows\\win.ini").is_err());
        assert!(read_backup(&bak_dir, "notes.json").is_err());

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&bak_dir);
    }
}
