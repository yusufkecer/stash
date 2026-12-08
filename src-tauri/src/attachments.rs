use std::path::Path;

use base64::Engine;
use uuid::Uuid;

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
    std::fs::copy(src, &dest).map_err(|e| format!("Görsel kopyalanamadı: {e}"))?;

    Ok(dest.to_string_lossy().to_string())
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

        // Reject UNC path
        assert!(copy_dropped_image(&dir, "\\\\evil\\share\\shot.png").is_err());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&src_dir);
    }
}
