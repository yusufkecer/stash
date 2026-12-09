use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use uuid::Uuid;

use crate::db::Database;

/// Minimum continuous orphan duration before an unreferenced attachment may be removed
/// (8 days). Backups do not embed image binaries, so a picture any backup in the folder
/// still shows counts as referenced too (see `cleanup_orphan_attachments_at`).
pub const ORPHAN_ATTACHMENT_MAX_AGE_SECS: u64 = 8 * 24 * 60 * 60;
const ORPHANS_STATE_FILENAME: &str = ".orphans.json";

pub fn is_network_or_unc_path(path: &str) -> bool {
    let trimmed = path.trim();
    matches!(
        trimmed.as_bytes(),
        [b'\\' | b'/', b'\\' | b'/', ..]
    )
}

pub fn save_pasted_image(
    attachments_dir: &Path,
    base64_data: &str,
    mime_type: &str,
) -> Result<String, String> {
    std::fs::create_dir_all(attachments_dir)
        .map_err(|e| format!("Failed to create attachments directory: {e}"))?;

    let cleaned = match base64_data.split_once(",") {
        Some((_, raw)) => raw,
        None => base64_data,
    };

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned.trim())
        .map_err(|e| format!("Failed to decode image data: {e}"))?;

    let ext = match mime_type.to_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    };

    let filename = format!("{}.{ext}", Uuid::new_v4());
    let file_path = attachments_dir.join(filename);

    std::fs::write(&file_path, bytes)
        .map_err(|e| format!("Failed to save image to disk: {e}"))?;

    Ok(file_path.to_string_lossy().to_string())
}

/// Copies a locally dropped image file into `$DATA/Stash/attachments` by writing fresh bytes
/// (never preserving an old source mtime) so it stays within Tauri's assetProtocol scope.
pub fn copy_dropped_image(attachments_dir: &Path, source_path: &str) -> Result<String, String> {
    if is_network_or_unc_path(source_path) {
        return Err("Images cannot be copied from network paths".to_string());
    }

    let src = Path::new(source_path);
    if !src.is_file() {
        return Err("Source image file not found".to_string());
    }

    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .ok_or_else(|| "Unsupported image extension".to_string())?;

    std::fs::create_dir_all(attachments_dir)
        .map_err(|e| format!("Failed to create attachments directory: {e}"))?;

    let bytes = std::fs::read(src).map_err(|e| format!("Failed to read image: {e}"))?;
    let dest = attachments_dir.join(format!("{}.{ext}", Uuid::new_v4()));
    std::fs::write(&dest, bytes).map_err(|e| format!("Failed to save image: {e}"))?;

    Ok(dest.to_string_lossy().to_string())
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn load_orphan_state(attachments_dir: &Path) -> HashMap<String, u64> {
    let state_path = attachments_dir.join(ORPHANS_STATE_FILENAME);
    let Ok(raw) = std::fs::read_to_string(state_path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_orphan_state(attachments_dir: &Path, orphans: &HashMap<String, u64>) {
    let state_path = attachments_dir.join(ORPHANS_STATE_FILENAME);
    if orphans.is_empty() {
        let _ = std::fs::remove_file(&state_path);
        return;
    }
    let Ok(payload) = serde_json::to_string_pretty(orphans) else {
        return;
    };
    let tmp_path = attachments_dir.join(format!(".orphans-{}.tmp", Uuid::new_v4()));
    if std::fs::write(&tmp_path, payload).is_ok() {
        if std::fs::rename(&tmp_path, &state_path).is_err() {
            // Fallback on Windows if rename over existing target fails
            let _ = std::fs::remove_file(&state_path);
            if std::fs::rename(&tmp_path, &state_path).is_err() {
                let _ = std::fs::remove_file(&tmp_path);
            }
        }
    }
}

/// Removes unreferenced files directly inside `attachments_dir` only after they have been
/// continuously unreferenced for at least 8 days (tracked in `.orphans.json`).
/// If a previously orphaned file is referenced again (e.g., via undo or backup restore),
/// its orphan timestamp is cleared. Never recurses into subdirectories or follows symlinks.
pub fn cleanup_orphan_attachments(
    db: &Database,
    attachments_dir: &Path,
    backups_dir: &Path,
) -> usize {
    cleanup_orphan_attachments_at(
        db,
        attachments_dir,
        Some(backups_dir),
        unix_now_secs(),
        ORPHAN_ATTACHMENT_MAX_AGE_SECS,
    )
}

pub fn cleanup_orphan_attachments_at(
    db: &Database,
    attachments_dir: &Path,
    backups_dir: Option<&Path>,
    now_secs: u64,
    min_orphan_age_secs: u64,
) -> usize {
    if !attachments_dir.is_dir() {
        return 0;
    }

    let Ok(mut contents) = db.list_all_tab_contents() else {
        return 0;
    };
    // A note kept only in a backup (one deleted for good, one changed since) must get its
    // pictures back when the backup is restored, so what backups show stays too
    if let Some(dir) = backups_dir {
        contents.extend(crate::backups::backup_file_texts(dir));
    }

    let Ok(entries) = std::fs::read_dir(attachments_dir) else {
        return 0;
    };

    let mut orphans = load_orphan_state(attachments_dir);
    let mut existing_files = std::collections::HashSet::new();
    let mut removed = 0usize;

    for entry in entries.flatten() {
        let path = entry.path();
        // Use symlink_metadata so we never follow symlinks and only touch direct regular files
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.is_empty() || file_name.starts_with('.') {
            continue;
        }

        existing_files.insert(file_name.to_string());

        let is_referenced = contents.iter().any(|html| html.contains(file_name));
        if is_referenced {
            orphans.remove(file_name);
            continue;
        }

        match orphans.get(file_name).copied() {
            None => {
                // First time observed as unreferenced — start the 8-day grace clock regardless of file mtime
                orphans.insert(file_name.to_string(), now_secs);
            }
            Some(first_seen) => {
                if now_secs.saturating_sub(first_seen) >= min_orphan_age_secs {
                    if std::fs::remove_file(&path).is_ok() {
                        orphans.remove(file_name);
                        existing_files.remove(file_name);
                        removed += 1;
                    }
                }
            }
        }
    }

    // Prune tracking entries for files that no longer exist on disk
    orphans.retain(|name, _| existing_files.contains(name));
    save_orphan_state(attachments_dir, &orphans);

    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_data_url_and_raw_base64_images_with_correct_extensions() {
        let dir = std::env::temp_dir().join(format!("stash-attach-test-{}", Uuid::new_v4()));
        let payload = b"fake-png-binary-content";
        let b64 = base64::engine::general_purpose::STANDARD.encode(payload);

        let png_path = save_pasted_image(&dir, &format!("data:image/png;base64,{b64}"), "image/png")
            .expect("should save png");
        assert!(png_path.ends_with(".png"));
        assert_eq!(std::fs::read(&png_path).unwrap(), payload);

        let jpg_path = save_pasted_image(&dir, &b64, "image/jpeg").expect("should save jpg");
        assert!(jpg_path.ends_with(".jpg"));
        assert_eq!(std::fs::read(&jpg_path).unwrap(), payload);

        let webp_path = save_pasted_image(&dir, &b64, "image/webp").expect("should save webp");
        assert!(webp_path.ends_with(".webp"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_base64_cleanly() {
        let dir = std::env::temp_dir().join(format!("stash-attach-bad-{}", Uuid::new_v4()));
        let err = save_pasted_image(&dir, "!!!not-valid-base64!!!", "image/png");
        assert!(err.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copies_local_dropped_image_and_rejects_unc_or_non_image() {
        let dir = std::env::temp_dir().join(format!("stash-copy-test-{}", Uuid::new_v4()));
        let src_dir = std::env::temp_dir().join(format!("stash-copy-src-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&src_dir).unwrap();

        let src_png = src_dir.join("shot.png");
        std::fs::write(&src_png, b"png-bytes").unwrap();

        let copied =
            copy_dropped_image(&dir, &src_png.to_string_lossy()).expect("copy dropped image");
        assert!(copied.starts_with(&dir.to_string_lossy().to_string()));
        assert_eq!(std::fs::read(&copied).unwrap(), b"png-bytes");

        // Reject non-image extension
        let src_exe = src_dir.join("evil.exe");
        std::fs::write(&src_exe, b"mz").unwrap();
        assert!(copy_dropped_image(&dir, &src_exe.to_string_lossy()).is_err());

        // Reject UNC & mixed-slash paths
        assert!(copy_dropped_image(&dir, "\\\\evil\\share\\shot.png").is_err());
        assert!(copy_dropped_image(&dir, "\\/evil\\share\\shot.png").is_err());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&src_dir);
    }

    #[test]
    fn cleanup_orphan_attachments_deletes_only_old_unreferenced_regular_files() {
        use crate::models::{utc_now_iso, NoteRecord, NoteTab, NoteWindowState};

        let db_path = std::env::temp_dir().join(format!("stash-gc-db-{}.sqlite", Uuid::new_v4()));
        let attach_dir = std::env::temp_dir().join(format!("stash-gc-att-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&attach_dir).unwrap();

        let db = Database::init(&db_path).expect("init db");
        let now = utc_now_iso();

        let make_note = |id: &str, html: &str, deleted_at: Option<String>| NoteRecord {
            id: id.to_string(),
            title: id.to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: Vec::new(),
            is_archived: false,
            deleted_at,
            reminder_at: None,
            reminder_notified: false,
            active_tab_id: format!("{id}-tab"),
            tabs: vec![NoteTab {
                id: format!("{id}-tab"),
                note_id: id.to_string(),
                title: "Sayfa 1".to_string(),
                content: html.to_string(),
                plain_text: String::new(),
                position: 0,
                updated_at: now.clone(),
            }],
            created_at: now.clone(),
            updated_at: now.clone(),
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
        };

        let active_note = make_note(
            "n-active",
            "<p><img src=\"http://asset.localhost/referenced.png\" /></p>",
            None,
        );
        let trashed_note = make_note(
            "n-trash",
            "<p><img src=\"stash-local://C%3A%5CStash%5Cattachments%5Ctrashed-ref.png\" /></p>",
            Some(now.clone()),
        );
        db.upsert_note(&active_note).unwrap();
        db.upsert_note(&trashed_note).unwrap();

        let thirty_days_ago = SystemTime::now() - Duration::from_secs(30 * 24 * 60 * 60);
        let write_aged = |name: &str, make_old_mtime: bool| {
            let p = attach_dir.join(name);
            std::fs::write(&p, b"img").unwrap();
            if make_old_mtime {
                let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
                f.set_modified(thirty_days_ago).unwrap();
            }
            p
        };

        let referenced_old = write_aged("referenced.png", true);
        let trashed_old = write_aged("trashed-ref.png", true);
        // Old mtime (30 days) that JUST became orphaned today -> MUST NOT be deleted on day 0
        let old_newly_orphaned = write_aged("old-newly-orphaned.png", true);
        let re_referenced = write_aged("re-referenced.png", true);
        // Only a backup shows it (its note was deleted for good)
        let backed_up = write_aged("backed-up.png", true);
        let bak_dir = std::env::temp_dir().join(format!("stash-gc-bak-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&bak_dir).unwrap();
        std::fs::write(
            bak_dir.join("stash-deleted-20261210-100000-000-n1.json"),
            r#"[{"tabs":[{"content":"<img src=\"http://asset.localhost/backed-up.png\">"}]}]"#,
        )
        .unwrap();
        // Files that are not backups do not count
        std::fs::write(bak_dir.join("notes.json"), "old-newly-orphaned.png").unwrap();

        // Subdirectory inside attachments must never be entered or deleted
        let sub_dir = attach_dir.join("nested");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let nested_file = sub_dir.join("keep-nested.png");
        std::fs::write(&nested_file, b"nested").unwrap();

        let day_0: u64 = 1_700_000_000;
        let day_5: u64 = day_0 + 5 * 24 * 60 * 60;
        let day_9: u64 = day_0 + 9 * 24 * 60 * 60;

        // Pass 1 (day 0): records newly orphaned files without deleting even 30-day-old files
        assert_eq!(
            cleanup_orphan_attachments_at(&db, &attach_dir, Some(&bak_dir), day_0, ORPHAN_ATTACHMENT_MAX_AGE_SECS),
            0
        );
        assert!(old_newly_orphaned.exists(), "30-day-old file newly orphaned today must stay");
        assert!(re_referenced.exists());

        // Pass 2 (day 5): re_referenced is restored into a note -> its orphan record must clear
        let restored_note = make_note(
            "n-restored",
            "<p><img src=\"http://asset.localhost/re-referenced.png\" /></p>",
            None,
        );
        db.upsert_note(&restored_note).unwrap();
        assert_eq!(
            cleanup_orphan_attachments_at(&db, &attach_dir, Some(&bak_dir), day_5, ORPHAN_ATTACHMENT_MAX_AGE_SECS),
            0
        );
        assert!(old_newly_orphaned.exists(), "orphan under 8 days must stay");

        // Pass 3 (day 9): old_newly_orphaned has been continuously orphaned >= 8 days -> deleted!
        assert_eq!(
            cleanup_orphan_attachments_at(&db, &attach_dir, Some(&bak_dir), day_9, ORPHAN_ATTACHMENT_MAX_AGE_SECS),
            1
        );
        assert!(referenced_old.exists(), "referenced file must stay");
        assert!(trashed_old.exists(), "trashed-note referenced file must stay");
        assert!(re_referenced.exists(), "re-referenced file must stay");
        assert!(backed_up.exists(), "a file a backup still shows must stay");
        assert!(!old_newly_orphaned.exists(), "continuously orphaned >= 8 days must be deleted");
        assert!(nested_file.exists(), "files inside subdirectories must never be touched");

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&attach_dir);
        let _ = std::fs::remove_dir_all(&bak_dir);
    }
}
