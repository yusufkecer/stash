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
    if lines
        .iter()
        .filter(|l| l.starts_with("  ") || l.starts_with('\t'))
        .count()
        >= 1
    {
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

pub fn text_to_note_payload(text: &str, locale: &str) -> (String, String, String) {
    let is_en = locale == "en";
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();

    if looks_like_code(trimmed) {
        let html = format!("<pre><code>{}</code></pre>", escape_html(trimmed));
        let title = if is_en {
            "Clipboard — Code"
        } else {
            "Pano — Kod"
        };
        return (title.to_string(), html, trimmed.to_string());
    }

    let fallback_title = if is_en { "Clipboard Note" } else { "Pano Notu" };
    let first_line = trimmed
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(fallback_title)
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
        return Err("Invalid image dimensions".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "Image size overflow".to_string())?;
    if rgba.len() < expected {
        return Err("Incomplete pixel data".to_string());
    }

    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("Failed to write PNG header: {e}"))?;
        writer
            .write_image_data(&rgba[..expected])
            .map_err(|e| format!("Failed to write PNG image data: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("Failed to finalize PNG: {e}"))?;
    }
    Ok(buf)
}

fn save_png_attachment(attachments_dir: &Path, png_bytes: &[u8]) -> Result<String, String> {
    std::fs::create_dir_all(attachments_dir)
        .map_err(|e| format!("Failed to create attachments directory: {e}"))?;
    let path = attachments_dir.join(format!("{}.png", Uuid::new_v4()));
    std::fs::write(&path, png_bytes)
        .map_err(|e| format!("Failed to save clipboard image: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

/// Captures the current OS clipboard and creates + opens a new sticky note.
/// Prefers non-empty text over bitmap images so rich copies from Word/Excel/browsers
/// capture editable text instead of a bitmap rendering; falls back to image if no text.
pub fn capture_clipboard_to_note(app: &AppHandle) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    let locale = state.db.get_app_locale();
    let is_en = locale == "en";
    let clip_tag = clipboard_tag(&state.db.list_tags().unwrap_or_default(), is_en);
    let tag = clip_tag.as_str();

    let input = match arboard::Clipboard::new() {
        Ok(mut cb) => {
            if let Ok(text) = cb.get_text() {
                if !text.trim().is_empty() {
                    let (title, html, plain) = text_to_note_payload(&text, &locale);
                    CreateNoteInput {
                        title: Some(title),
                        content: Some(html),
                        plain_text: Some(plain),
                        color: None,
                        tags: Some(vec![tag.to_string()]),
                    }
                } else {
                    capture_image_from_clipboard(&mut cb, &state.attachments_dir, is_en, tag)?
                }
            } else {
                capture_image_from_clipboard(&mut cb, &state.attachments_dir, is_en, tag)?
            }
        }
        Err(_) => CreateNoteInput::default(),
    };

    let note = state.create_note(input)?;
    windows::open_note_window(app, &note)?;
    windows::emit_notes_changed(app);
    Ok(note)
}

/// Picks the tag for clipboard notes. Once either `pano` or `clipboard` is in use it keeps
/// being reused, so switching the UI language does not split clipboard notes across two tags.
fn clipboard_tag(known_tags: &[String], is_en: bool) -> String {
    let (preferred, other) = if is_en {
        ("clipboard", "pano")
    } else {
        ("pano", "clipboard")
    };
    let in_use = |name: &str| known_tags.iter().any(|t| t == name);
    if in_use(preferred) || !in_use(other) {
        preferred.to_string()
    } else {
        other.to_string()
    }
}

fn capture_image_from_clipboard(
    cb: &mut arboard::Clipboard,
    attachments_dir: &Path,
    is_en: bool,
    tag: &str,
) -> Result<CreateNoteInput, String> {
    let Ok(img) = cb.get_image() else {
        return Ok(CreateNoteInput::default());
    };
    let Some((w, h)) = u32::try_from(img.width)
        .ok()
        .zip(u32::try_from(img.height).ok())
    else {
        return Ok(CreateNoteInput::default());
    };
    let Ok(png_bytes) = encode_rgba_to_png(w, h, img.bytes.as_ref()) else {
        return Ok(CreateNoteInput::default());
    };
    let saved_path = save_png_attachment(attachments_dir, &png_bytes)?;
    let encoded = encode_uri_component_simple(&saved_path);
    let (title, alt, plain) = if is_en {
        ("Clipboard — Screenshot", "Clipboard image", "[Screenshot]")
    } else {
        ("Pano — Ekran Görüntüsü", "Pano görseli", "[Ekran görüntüsü]")
    };
    Ok(CreateNoteInput {
        title: Some(title.to_string()),
        content: Some(format!(
            "<p><img src=\"stash-local://{encoded}\" alt=\"{alt}\" /></p>"
        )),
        plain_text: Some(plain.to_string()),
        color: None,
        tags: Some(vec![tag.to_string()]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_plain_text_and_escapes_html_safely() {
        let (title, html, plain) =
            text_to_note_payload("Alışveriş <script>alert(1)</script>\n\nSüt & Ekmek", "tr");
        assert!(title.starts_with("Alışveriş"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("Süt &amp; Ekmek"));
        assert!(!html.contains("<script>"));
        assert!(plain.contains("Süt & Ekmek"));
    }

    #[test]
    fn normalizes_crlf_and_standalone_cr_line_endings() {
        let (title, html, plain) = text_to_note_payload("Line 1\rLine 2\r\rLine 3\r\nLine 4", "en");
        assert_eq!(title, "Line 1");
        assert_eq!(plain, "Line 1\nLine 2\n\nLine 3\nLine 4");
        assert_eq!(html, "<p>Line 1<br>Line 2</p><p>Line 3<br>Line 4</p>");
    }

    #[test]
    fn detects_code_snippets_and_localizes_title() {
        let snippet = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}";
        let (title_tr, html, _) = text_to_note_payload(snippet, "tr");
        assert_eq!(title_tr, "Pano — Kod");
        assert!(html.starts_with("<pre><code>"));
        assert!(html.contains("pub fn add"));

        let (title_en, _, _) = text_to_note_payload(snippet, "en");
        assert_eq!(title_en, "Clipboard — Code");
    }

    #[test]
    fn clipboard_tag_reuses_the_tag_already_in_use() {
        assert_eq!(clipboard_tag(&[], true), "clipboard");
        assert_eq!(clipboard_tag(&[], false), "pano");
        assert_eq!(clipboard_tag(&["pano".to_string()], true), "pano");
        assert_eq!(clipboard_tag(&["clipboard".to_string()], false), "clipboard");
        assert_eq!(
            clipboard_tag(&["pano".to_string(), "clipboard".to_string()], true),
            "clipboard"
        );
    }

    #[test]
    fn encodes_rgba_pixels_into_valid_png() {
        let rgba = [255u8, 0, 0, 255].repeat(4);
        let bytes = encode_rgba_to_png(2, 2, &rgba).expect("encode 2x2 png");
        assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
