use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::Utc;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::attachments;
use crate::db::Database;
use crate::state::AppState;

pub const MAX_DAILY_BACKUPS: usize = 7;

static BACKUP_LOCK: Mutex<()> = Mutex::new(());

fn backup_filename_for_date(date_ymd: &str) -> String {
    format!("stash-backup-{date_ymd}.json")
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
    let tmp = backups_dir.join(format!(".stash-backup-{date_ymd}-{}.tmp", Uuid::new_v4()));
    std::fs::write(&tmp, payload).map_err(|e| format!("Failed to write backup: {e}"))?;
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Failed to move backup file into place: {e}")
    })?;

    prune_old_backups(backups_dir, MAX_DAILY_BACKUPS);
    Ok(Some(target))
}

pub fn run_daily_backup(db: &Database, backups_dir: &Path) -> Result<Option<PathBuf>, String> {
    let today = Utc::now().format("%Y-%m-%d").to_string();
    run_daily_backup_for_date(db, backups_dir, &today)
}

fn prune_old_backups(backups_dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(backups_dir) else {
        return;
    };

    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("stash-backup-") && n.ends_with(".json"))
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

/// Runs automatic daily backups quietly in the background (shortly after launch and every 12h).
pub fn start_backup_loop(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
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
}
