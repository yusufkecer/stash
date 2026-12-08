use std::path::Path;

use chrono::Utc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::attachments;
use crate::models::{
    normalize_iso, utc_now_iso, CreateNoteInput, DockSide, NoteRecord, NoteTab, SaveImageInput,
    UpdateStyleInput, UpdateTabContentInput,
};
use crate::state::{AppState, HUB_THEME_SETTING_KEY, MAX_TABS_PER_NOTE};
use crate::windows;

fn validate_external_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    let lower = trimmed.to_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
    {
        Ok(trimmed.to_string())
    } else {
        Err("Yalnızca http, https ve mailto bağlantıları açılabilir".to_string())
    }
}

fn validate_local_path(path: &str) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Dosya yolu boş".to_string());
    }
    if attachments::is_network_or_unc_path(trimmed) {
        return Err("Güvenlik nedeniyle ağ (UNC) yolları açılamaz".to_string());
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return Err("Dosya veya klasör bulunamadı".to_string());
    }
    Ok(trimmed.to_string())
}

#[tauri::command]
pub fn get_note(state: State<'_, AppState>, id: String) -> Result<NoteRecord, String> {
    state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Not bulunamadı".to_string())
}

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>) -> Result<Vec<NoteRecord>, String> {
    state.db.list_notes()
}

#[tauri::command]
pub async fn create_note(
    app: AppHandle,
    state: State<'_, AppState>,
    input: Option<CreateNoteInput>,
) -> Result<NoteRecord, String> {
    let note = state.create_note(input.unwrap_or_default())?;
    windows::open_note_window(&app, &note)?;
    windows::emit_notes_changed(&app);
    Ok(note)
}

#[tauri::command]
pub async fn open_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    let was_hidden_from_active = record.is_archived || record.deleted_at.is_some();
    record.window.is_open = true;
    record.is_archived = false;
    record.deleted_at = None;
    if was_hidden_from_active {
        record.updated_at = utc_now_iso();
        state.db.upsert_note(&record)?;
    } else {
        state.db.set_window_open(&id, true)?;
    }

    windows::open_note_window(&app, &record)?;
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn update_tab_content(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateTabContentInput,
) -> Result<NoteRecord, String> {
    let now = utc_now_iso();
    state.db.update_tab_content(
        &input.note_id,
        &input.tab_id,
        input.note_title.as_deref(),
        &input.content,
        &input.plain_text,
        &now,
    )?;

    let record = state
        .db
        .get_note(&input.note_id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    if let Some(win) = app.get_webview_window(&windows::note_window_label(&record.id)) {
        let title = if record.title.trim().is_empty() {
            "Stash Note".to_string()
        } else {
            record.title.clone()
        };
        let _ = win.set_title(&title);
    }

    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn add_note_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    note_id: String,
    title: Option<String>,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    if record.tabs.len() >= MAX_TABS_PER_NOTE {
        return Err(format!(
            "Bir notta en fazla {MAX_TABS_PER_NOTE} sekme olabilir"
        ));
    }

    let now = utc_now_iso();
    let next_pos = record.tabs.len() as i32;
    let tab_id = Uuid::new_v4().to_string();
    let tab_title = title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Sayfa {}", next_pos + 1));

    record.tabs.push(NoteTab {
        id: tab_id.clone(),
        note_id: record.id.clone(),
        title: tab_title,
        content: String::new(),
        plain_text: String::new(),
        position: next_pos,
        updated_at: now.clone(),
    });
    record.active_tab_id = tab_id;
    record.updated_at = now;

    state.db.upsert_note(&record)?;
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn rename_note_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    note_id: String,
    tab_id: String,
    title: String,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Ok(record);
    }

    let now = utc_now_iso();
    if let Some(tab) = record.tabs.iter_mut().find(|t| t.id == tab_id) {
        tab.title = trimmed.to_string();
        tab.updated_at = now.clone();
    } else {
        return Err("Sekme bulunamadı".to_string());
    }
    record.updated_at = now;

    state.db.upsert_note(&record)?;
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn delete_note_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    note_id: String,
    tab_id: String,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    if record.tabs.len() <= 1 {
        return Err("Son sekme silinemez".to_string());
    }

    record.tabs.retain(|t| t.id != tab_id);
    for (idx, tab) in record.tabs.iter_mut().enumerate() {
        tab.position = idx as i32;
    }

    if record.active_tab_id == tab_id {
        if let Some(first) = record.tabs.first() {
            record.active_tab_id = first.id.clone();
        }
    }

    record.updated_at = utc_now_iso();
    state.db.upsert_note(&record)?;
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn set_active_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    note_id: String,
    tab_id: String,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    if record.tabs.iter().any(|t| t.id == tab_id) {
        record.active_tab_id = tab_id;
        state.db.upsert_note(&record)?;
        windows::emit_note_updated(&app, &record);
    }
    Ok(record)
}

#[tauri::command]
pub fn update_note_style(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateStyleInput,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&input.id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    let mut note_meta_changed = false;
    if let Some(color) = input.color {
        record.color = color;
        note_meta_changed = true;
    }
    if input.clear_title_color == Some(true) {
        record.title_color = None;
        note_meta_changed = true;
    } else if let Some(tc) = input.title_color {
        record.title_color = Some(tc);
        note_meta_changed = true;
    }
    if let Some(opacity) = input.opacity {
        record.window.opacity = opacity.clamp(0.45, 1.0);
    }
    if let Some(font_scale) = input.font_scale {
        record.window.font_scale = font_scale.clamp(0.75, 1.75);
    }

    if note_meta_changed {
        record.updated_at = utc_now_iso();
        state.db.upsert_note(&record)?;
    } else {
        state.db.update_window_state(&record.id, &record.window)?;
    }
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

fn normalize_tags(raw: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in raw {
        let cleaned = item
            .trim()
            .trim_start_matches('#')
            .trim()
            .replace('İ', "i")
            .to_lowercase();
        if cleaned.is_empty() || cleaned.len() > 28 {
            continue;
        }
        if seen.insert(cleaned.clone()) {
            out.push(cleaned);
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

#[tauri::command]
pub fn update_note_tags(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    tags: Vec<String>,
) -> Result<NoteRecord, String> {
    let normalized = normalize_tags(tags);
    let now = utc_now_iso();
    state.db.update_note_tags(&id, &normalized, &now)?;

    let record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn get_hub_theme(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state
        .db
        .get_setting(HUB_THEME_SETTING_KEY)?
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "midnight".to_string()))
}

#[tauri::command]
pub fn set_hub_theme(state: State<'_, AppState>, color: String) -> Result<String, String> {
    let trimmed = color.trim().to_string();
    if trimmed.is_empty() {
        return Err("Geçersiz tema".to_string());
    }
    state.db.set_setting(HUB_THEME_SETTING_KEY, &trimmed)?;
    Ok(trimmed)
}

#[tauri::command]
pub fn apply_bulk_note_style(
    app: AppHandle,
    opacity: Option<f64>,
    font_scale: Option<f64>,
) -> Result<usize, String> {
    windows::apply_bulk_note_style(&app, opacity, font_scale)
}

#[tauri::command]
pub fn dock_all_notes(app: AppHandle, side: Option<DockSide>) -> Result<usize, String> {
    windows::dock_all_open_notes(&app, side)
}

#[tauri::command]
pub fn set_note_pinned(app: AppHandle, id: String, pinned: bool) -> Result<NoteRecord, String> {
    windows::set_note_pinned(&app, &id, pinned)
}

#[tauri::command]
pub fn set_note_locked(app: AppHandle, id: String, locked: bool) -> Result<NoteRecord, String> {
    windows::set_note_locked(&app, &id, locked)
}

#[tauri::command]
pub fn set_note_collapsed(
    app: AppHandle,
    id: String,
    collapsed: bool,
) -> Result<NoteRecord, String> {
    windows::set_note_collapsed(&app, &id, collapsed)
}

#[tauri::command]
pub fn set_note_docked(
    app: AppHandle,
    id: String,
    side: Option<DockSide>,
) -> Result<NoteRecord, String> {
    windows::set_note_docked(&app, &id, side)
}

#[tauri::command]
pub fn close_note(app: AppHandle, id: String) -> Result<(), String> {
    windows::close_note_window(&app, &id)
}

#[tauri::command]
pub fn set_note_archived(app: AppHandle, id: String, archived: bool) -> Result<NoteRecord, String> {
    windows::archive_note(&app, &id, archived)
}

#[tauri::command]
pub fn move_note_to_trash(app: AppHandle, id: String) -> Result<NoteRecord, String> {
    windows::trash_note(&app, &id)
}

#[tauri::command]
pub fn restore_note_from_trash(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<NoteRecord, String> {
    let mut record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    record.deleted_at = None;
    record.is_archived = false;
    record.updated_at = utc_now_iso();
    state.db.upsert_note(&record)?;
    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn delete_note_permanently(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&windows::note_window_label(&id)) {
        let _ = win.close();
    }
    state.db.delete_note_permanently(&id)?;
    windows::emit_notes_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn empty_trash(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let ids = state.db.empty_trash()?;
    for id in &ids {
        if let Some(win) = app.get_webview_window(&windows::note_window_label(id)) {
            let _ = win.close();
        }
    }
    windows::emit_notes_changed(&app);
    Ok(ids.len())
}

#[tauri::command]
pub fn set_note_reminder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    reminder_at: Option<String>,
) -> Result<NoteRecord, String> {
    let normalized = reminder_at.map(|iso| normalize_iso(&iso));
    let now = utc_now_iso();
    state
        .db
        .set_note_reminder(&id, normalized.as_deref(), &now)?;

    let record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Not bulunamadı".to_string())?;

    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn save_pasted_image(
    state: State<'_, AppState>,
    input: SaveImageInput,
) -> Result<String, String> {
    attachments::save_pasted_image(&state.attachments_dir, &input.base64_data, &input.mime_type)
}

#[tauri::command]
pub fn copy_dropped_image(
    state: State<'_, AppState>,
    source_path: String,
) -> Result<String, String> {
    attachments::copy_dropped_image(&state.attachments_dir, &source_path)
}

#[tauri::command]
pub fn open_external_path(app: AppHandle, path: String) -> Result<(), String> {
    let validated = validate_local_path(&path)?;
    app.opener()
        .open_path(validated, None::<&str>)
        .map_err(|e| format!("Dosya açılamadı: {e}"))
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let validated = validate_external_url(&url)?;
    app.opener()
        .open_url(validated, None::<&str>)
        .map_err(|e| format!("Bağlantı açılamadı: {e}"))
}

#[tauri::command]
pub fn export_notes(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<String, String> {
    let notes: Vec<NoteRecord> = state
        .db
        .list_notes()?
        .into_iter()
        .filter(|n| n.deleted_at.is_none())
        .collect();

    let (ext, payload) = match format.as_str() {
        "json" => (
            "json",
            serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?,
        ),
        _ => {
            let mut md = String::from("# Stash Notları\n\n");
            for note in &notes {
                let heading = if note.title.trim().is_empty() {
                    "Başlıksız Not"
                } else {
                    note.title.trim()
                };
                md.push_str(&format!("## {heading}\n\n"));
                for tab in &note.tabs {
                    if note.tabs.len() > 1 {
                        md.push_str(&format!("### {}\n\n", tab.title));
                    }
                    if !tab.plain_text.trim().is_empty() {
                        md.push_str(tab.plain_text.trim());
                        md.push_str("\n\n");
                    }
                }
                md.push_str("---\n\n");
            }
            ("md", md)
        }
    };

    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().desktop_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| e.to_string())?;

    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let file_path = target_dir.join(format!("stash-export-{stamp}.{ext}"));
    std::fs::write(&file_path, payload).map_err(|e| format!("Dışa aktarılamadı: {e}"))?;

    Ok(file_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn import_notes_json(
    app: AppHandle,
    state: State<'_, AppState>,
    json_content: String,
) -> Result<usize, String> {
    let mut imported: Vec<NoteRecord> = serde_json::from_str(&json_content)
        .map_err(|e| format!("Geçersiz JSON yedek dosyası: {e}"))?;

    for note in &mut imported {
        if note.id.trim().is_empty() {
            note.id = Uuid::new_v4().to_string();
        }
        if note.tabs.is_empty() {
            let tab_id = Uuid::new_v4().to_string();
            let now = utc_now_iso();
            note.active_tab_id = tab_id.clone();
            note.tabs.push(NoteTab {
                id: tab_id,
                note_id: note.id.clone(),
                title: "Sayfa 1".to_string(),
                content: String::new(),
                plain_text: String::new(),
                position: 0,
                updated_at: now,
            });
        }
    }

    let applied = state.db.import_notes_safe(imported)?;
    let count = applied.len();

    for note in &applied {
        if note.is_archived || note.deleted_at.is_some() {
            if let Some(win) = app.get_webview_window(&windows::note_window_label(&note.id)) {
                let _ = win.close();
            }
        }
        windows::emit_note_updated(&app, note);
    }
    windows::emit_notes_changed(&app);
    Ok(count)
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|e| format!("Autostart durumu alınamadı: {e}"))
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Autostart açılamadı: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Autostart kapatılamadı: {e}"))?;
    }
    manager.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn show_all_notes(app: AppHandle) -> Result<(), String> {
    windows::show_all_notes(&app)
}

#[tauri::command]
pub fn hide_all_notes(app: AppHandle) -> Result<(), String> {
    windows::hide_all_notes(&app)
}

#[tauri::command]
pub async fn open_hub(app: AppHandle) -> Result<(), String> {
    windows::open_hub_window(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_validation_allows_only_safe_schemes() {
        assert!(validate_external_url("https://example.com").is_ok());
        assert!(validate_external_url("http://localhost:1420").is_ok());
        assert!(validate_external_url("mailto:test@example.com").is_ok());

        assert!(validate_external_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("ms-msdt:/id").is_err());
        assert!(validate_external_url("").is_err());
    }

    #[test]
    fn local_path_validation_rejects_unc_and_missing_files() {
        assert!(validate_local_path("\\\\evil\\share\\payload.exe").is_err());
        assert!(validate_local_path("//evil/share/payload.exe").is_err());
        assert!(validate_local_path("").is_err());
        assert!(validate_local_path("C:\\nonexistent\\path\\file.txt").is_err());

        let temp_file = std::env::temp_dir().join(format!("stash-path-test-{}.txt", Uuid::new_v4()));
        std::fs::write(&temp_file, b"ok").unwrap();
        assert!(validate_local_path(&temp_file.to_string_lossy()).is_ok());
        let _ = std::fs::remove_file(&temp_file);
    }

    #[test]
    fn normalize_tags_strips_hashes_deduplicates_and_caps_count() {
        let tags = normalize_tags(vec![
            " #İş ".to_string(),
            "iş".to_string(),
            "#Kod".to_string(),
            "kod".to_string(),
            "   ".to_string(),
            "#".to_string(),
        ]);
        assert_eq!(tags, vec!["iş".to_string(), "kod".to_string()]);
    }
}
