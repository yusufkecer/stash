use std::path::Path;

use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::models::{CreateNoteInput, NoteRecord};
use crate::state::AppState;
use crate::windows;

pub fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn encode_uri_component_simple(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

pub fn looks_like_code(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return false;
    }

    let mut score = 0;
    let code_keywords = [
        "function ",
        "const ",
        "let ",
        "var ",
        "import ",
        "export ",
        "return ",
        "class ",
        "interface ",
        "fn ",
        "pub fn ",
        "struct ",
        "impl ",
        "def ",
        "async ",
        "SELECT ",
        "FROM ",
        "WHERE ",
    ];
    if code_keywords.iter().any(|k| trimmed.contains(k)) {
        score += 2;
    }
    if trimmed.contains("=>") || trimmed.contains("::") || trimmed.contains("->") {
        score += 1;
    }
    if lines.iter().filter(|l| l.starts_with("  ") || l.starts_with('\t')).count() >= 1 {
        score += 1;
    }
    if lines
        .iter()
        .filter(|l| {
            let t = l.trim();
            t.ends_with(';') || t.ends_with('{') || t.ends_with('}')
        })
        .count()
        >= 2
    {
        score += 2;
    }
    score >= 3
}

pub fn text_to_note_payload(text: &str) -> (String, String, String) {
    let normalized = text.replace("\r\n", "\n");
    let trimmed = normalized.trim();

    if looks_like_code(trimmed) {
        let html = format!("<pre><code>{}</code></pre>", escape_html(trimmed));
        return ("Pano — Kod".to_string(), html, trimmed.to_string());
    }

    let first_line = trimmed
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Pano Notu")
        .trim();
    let title: String = if first_line.chars().count() > 42 {
        let mut s: String = first_line.chars().take(42).collect();
        s.push('…');
        s
    } else {
        first_line.to_string()
    };

    let paragraphs: Vec<String> = trimmed
        .split("\n\n")
        .map(|block| {
            let inner = block
                .lines()
                .map(escape_html)
                .collect::<Vec<_>>()
                .join("<br>");
            format!("<p>{inner}</p>")
        })
        .collect();

    (title, paragraphs.join(""), trimmed.to_string())
}

pub fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Geçersiz görsel boyutu".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "Görsel boyutu taşması".to_string())?;
    if rgba.len() < expected {
        return Err("Eksik piksel verisi".to_string());
    }

    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG başlığı yazılamadı: {e}"))?;
        writer
            .write_image_data(&rgba[..expected])
            .map_err(|e| format!("PNG verisi yazılamadı: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("PNG sonlandırılamadı: {e}"))?;
    }
    Ok(buf)
}

fn save_png_attachment(attachments_dir: &Path, png_bytes: &[u8]) -> Result<String, String> {
    std::fs::create_dir_all(attachments_dir)
        .map_err(|e| format!("Ek dosya klasörü oluşturulamadı: {e}"))?;
    let path = attachments_dir.join(format!("{}.png", Uuid::new_v4()));
    std::fs::write(&path, png_bytes).map_err(|e| format!("Pano görseli kaydedilemedi: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

/// Captures the current OS clipboard (image or text/code) and creates + opens a new sticky note.
/// Falls back to an empty note if the clipboard is empty.
pub fn capture_clipboard_to_note(app: &AppHandle) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();

    let input = match arboard::Clipboard::new() {
        Ok(mut cb) => {
            if let Ok(img) = cb.get_image() {
                let dims = u32::try_from(img.width)
                    .ok()
                    .zip(u32::try_from(img.height).ok());
                if let Some((w, h)) = dims {
                    if let Ok(png_bytes) = encode_rgba_to_png(w, h, img.bytes.as_ref()) {
                        let saved_path = save_png_attachment(&state.attachments_dir, &png_bytes)?;
                        let encoded = encode_uri_component_simple(&saved_path);
                        CreateNoteInput {
                            title: Some("Pano — Ekran Görüntüsü".to_string()),
                            content: Some(format!(
                                "<p><img src=\"stash-local://{encoded}\" alt=\"Pano görseli\" /></p>"
                            )),
                            plain_text: Some("[Ekran görüntüsü]".to_string()),
                            color: None,
                            tags: Some(vec!["pano".to_string()]),
                        }
                    } else {
                        CreateNoteInput::default()
                    }
                } else {
                    CreateNoteInput::default()
                }
            } else if let Ok(text) = cb.get_text() {
                if text.trim().is_empty() {
                    CreateNoteInput::default()
                } else {
                    let (title, html, plain) = text_to_note_payload(&text);
                    CreateNoteInput {
                        title: Some(title),
                        content: Some(html),
                        plain_text: Some(plain),
                        color: None,
                        tags: Some(vec!["pano".to_string()]),
                    }
                }
            } else {
                CreateNoteInput::default()
            }
        }
        Err(_) => CreateNoteInput::default(),
    };

    let note = state.create_note(input)?;
    windows::open_note_window(app, &note)?;
    windows::emit_notes_changed(app);
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_plain_text_and_escapes_html_safely() {
        let (title, html, plain) =
            text_to_note_payload("Alışveriş <script>alert(1)</script>\n\nSüt & Ekmek");
        assert!(title.starts_with("Alışveriş"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("Süt &amp; Ekmek"));
        assert!(!html.contains("<script>"));
        assert!(plain.contains("Süt & Ekmek"));
    }

    #[test]
    fn detects_code_snippets_and_wraps_in_pre_code() {
        let snippet = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}";
        let (title, html, _) = text_to_note_payload(snippet);
        assert_eq!(title, "Pano — Kod");
        assert!(html.starts_with("<pre><code>"));
        assert!(html.contains("pub fn add"));
    }

    #[test]
    fn encodes_rgba_pixels_into_valid_png() {
        // 2x2 RGBA pixels (16 bytes)
        let rgba = [255u8, 0, 0, 255].repeat(4);
        let bytes = encode_rgba_to_png(2, 2, &rgba).expect("encode 2x2 png");
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
