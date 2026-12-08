use std::path::Path;
use std::time::{Duration, SystemTime};

use base64::Engine;
use uuid::Uuid;

use crate::db::Database;

/// Minimum age before an unreferenced attachment may be removed (8 days:
/// daily JSON backups are kept for 7 days and do not embed image binaries).
pub const ORPHAN_ATTACHMENT_MAX_AGE: Duration = Duration::from_secs(8 * 24 * 60 * 60);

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
        .map_err(|e| format!("Ek dosya klasörü oluşturulamadı: {e}"))?;

    let cleaned = match base64_data.split_once(",") {
        Some((_, raw)) => raw,
        None => base64_data,
    };

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned.trim())
        .map_err(|e| format!("Görsel verisi çözümlenemedi: {e}"))?;

    let ext = match mime_type.to_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    };

    let filename = format!("{}.{ext}", Uuid::new_v4());
    let file_path = attachments_dir.join(filename);

    std::fs::write(&file_path, bytes)
        .map_err(|e| format!("Görsel diske kaydedilemedi: {e}"))?;

    Ok(file_path.to_string_lossy().to_string())
}

/// Copies a locally dropped image file into `$APPDATA/attachments` so it stays
/// within Tauri's assetProtocol scope and survives if the original file is moved or deleted.
pub fn copy_dropped_image(attachments_dir: &Path, source_path: &str) -> Result<String, String> {
    if is_network_or_unc_path(source_path) {
        return Err("Ağ yollarından görsel kopyalanamaz".to_string());
    }

    let src = Path::new(source_path);
    if !src.is_file() {
        return Err("Kaynak görsel dosyası bulunamadı".to_string());
    }

    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .ok_or_else(|| "Desteklenmeyen görsel uzantısı".to_string())?;

    std::fs::create_dir_all(attachments_dir)
        .map_err(|e| format!("Ek dosya klasörü oluşturulamadı: {e}"))?;

    let dest = attachments_dir.join(format!("{}.{ext}", Uuid::new_v4()));
    // Stream into a freshly created file instead of `fs::copy`: on Windows `fs::copy` keeps the
    // source's modified time, which would let orphan cleanup treat a just-dropped old photo as stale.
    let copy_result = std::fs::File::open(src).and_then(|mut reader| {
        let mut writer = std::fs::File::create(&dest)?;
        std::io::copy(&mut reader, &mut writer)?;
        Ok(())
    });
    if let Err(e) = copy_result {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("Görsel kopyalanamadı: {e}"));
    }

    Ok(dest.to_string_lossy().to_string())
}

/// Removes unreferenced files directly inside `attachments_dir` whose modified time
/// is older than 8 days and whose filename does not appear in any tab's `content`
/// (including archived and trashed notes). Never recurses into subdirectories or follows symlinks.
pub fn cleanup_orphan_attachments(db: &Database, attachments_dir: &Path) -> usize {
    cleanup_orphan_attachments_with_age(db, attachments_dir, ORPHAN_ATTACHMENT_MAX_AGE)
}

fn cleanup_orphan_attachments_with_age(
    db: &Database,
    attachments_dir: &Path,
    min_age: Duration,
) -> usize {
    if !attachments_dir.is_dir() {
        return 0;
    }

    let Ok(contents) = db.list_all_tab_contents() else {
        return 0;
    };

    let Ok(entries) = std::fs::read_dir(attachments_dir) else {
        return 0;
    };

    let now = SystemTime::now();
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

        let Ok(modified) = meta.modified() else {
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age < min_age {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.is_empty() {
            continue;
        }

        let is_referenced = contents.iter().any(|html| html.contains(file_name));
        if !is_referenced && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }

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
        // Source is a year old; the copy must still get a fresh modified time
        let year_ago = SystemTime::now() - Duration::from_secs(365 * 24 * 60 * 60);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&src_png)
            .unwrap()
            .set_modified(year_ago)
            .unwrap();

        let copied =
            copy_dropped_image(&dir, &src_png.to_string_lossy()).expect("copy dropped image");
        assert!(copied.starts_with(&dir.to_string_lossy().to_string()));
        assert_eq!(std::fs::read(&copied).unwrap(), b"png-bytes");
        let copied_age = SystemTime::now()
            .duration_since(std::fs::metadata(&copied).unwrap().modified().unwrap())
            .unwrap_or_default();
        assert!(
            copied_age < ORPHAN_ATTACHMENT_MAX_AGE,
            "dropped copy must not inherit the source's old modified time"
        );

        // Reject non-image extension
        let src_exe = src_dir.join("evil.exe");
        std::fs::write(&src_exe, b"mz").unwrap();
        assert!(copy_dropped_image(&dir, &src_exe.to_string_lossy()).is_err());

        // Reject UNC path
        assert!(copy_dropped_image(&dir, "\\\\evil\\share\\shot.png").is_err());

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

        let nine_days_ago = SystemTime::now() - Duration::from_secs(9 * 24 * 60 * 60);

        let write_aged = |name: &str, make_old: bool| {
            let p = attach_dir.join(name);
            std::fs::write(&p, b"img").unwrap();
            if make_old {
                let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
                f.set_modified(nine_days_ago).unwrap();
            }
            p
        };

        let referenced_old = write_aged("referenced.png", true);
        let trashed_old = write_aged("trashed-ref.png", true);
        let fresh_orphan = write_aged("fresh-orphan.png", false);
        let stale_orphan = write_aged("stale-orphan.png", true);

        // Subdirectory inside attachments must never be entered or deleted
        let sub_dir = attach_dir.join("nested");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let nested_file = sub_dir.join("keep-nested.png");
        std::fs::write(&nested_file, b"nested").unwrap();
        let nf = std::fs::OpenOptions::new()
            .write(true)
            .open(&nested_file)
            .unwrap();
        nf.set_modified(nine_days_ago).unwrap();

        let removed = cleanup_orphan_attachments(&db, &attach_dir);
        assert_eq!(removed, 1);

        assert!(referenced_old.exists(), "referenced file must stay");
        assert!(trashed_old.exists(), "trashed-note referenced file must stay");
        assert!(fresh_orphan.exists(), "recent orphan (< 8 days) must stay");
        assert!(!stale_orphan.exists(), "old unreferenced orphan (> 8 days) must be deleted");
        assert!(nested_file.exists(), "files inside subdirectories must never be touched");

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&attach_dir);
    }
}
