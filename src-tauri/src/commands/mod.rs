use std::path::Path;

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::attachments;
use crate::backups;
use crate::clipboard;
use crate::models::{
    canonicalize_tags, normalize_iso, normalize_tags_for_locale, utc_now_iso, CreateNoteInput,
    DockSide, NoteRecord, NoteSummary, NoteTab, SaveImageInput, UpdateStyleInput,
    UpdateTabContentInput,
};
use crate::state::{
    AppState, APP_LOCALE_SETTING_KEY, HUB_THEME_SETTING_KEY, MAX_TABS_PER_NOTE,
};
use crate::tray;
use crate::windows;

/// macOS executable and installer bundle types that exist as directories on disk.
const DANGEROUS_BUNDLE_EXTENSIONS: &[&str] = &[
    "action",
    "app",
    "mpkg",
    "pkg",
    "prefpane",
    "saver",
    "scptd",
    "service",
    "sparsebundle",
    "workflow",
];

const DANGEROUS_EXECUTABLE_EXTENSIONS: &[&str] = &[
    "action",
    "ade",
    "adp",
    "app",
    "applescript",
    "application",
    "appref-ms",
    "appx",
    "bash",
    "bat",
    "cdr",
    "chm",
    "cmd",
    "com",
    "command",
    "cpl",
    "csh",
    "diagcab",
    "dmg",
    "dylib",
    "exe",
    "fileloc",
    "fish",
    "gadget",
    "hta",
    "img",
    "inetloc",
    "inf",
    "ins",
    "iso",
    "isp",
    "jar",
    "js",
    "jse",
    "ksh",
    "library-ms",
    "lnk",
    "mobileconfig",
    "mpkg",
    "msc",
    "msh",
    "msh1",
    "msh2",
    "mshxml",
    "msi",
    "msix",
    "msp",
    "mst",
    "pif",
    "pkg",
    "ps1",
    "ps1xml",
    "ps2",
    "psc1",
    "psd1",
    "psm1",
    "py",
    "pyw",
    "reg",
    "scf",
    "scpt",
    "scptd",
    "scr",
    "searchconnector-ms",
    "settingcontent-ms",
    "sh",
    "shb",
    "shs",
    "sparseimage",
    "tcsh",
    "terminal",
    "tool",
    "url",
    "vb",
    "vbe",
    "vbs",
    "vhd",
    "vhdx",
    "vxd",
    "webloc",
    "workflow",
    "wsc",
    "wsf",
    "wsh",
    "zsh",
];

#[cfg(windows)]
fn has_ntfs_ads_colon(trimmed: &str) -> bool {
    // Allow drive letter colon at index 1 (e.g. `C:\...`), reject any subsequent colon (NTFS ADS)
    let rest = if trimmed.as_bytes().get(1) == Some(&b':')
        && trimmed.as_bytes().first().is_some_and(|b| b.is_ascii_alphabetic())
    {
        &trimmed[2..]
    } else {
        trimmed
    };
    rest.contains(':')
}

#[cfg(not(windows))]
fn has_ntfs_ads_colon(_trimmed: &str) -> bool {
    // Colon is a legal POSIX filename character on macOS/Linux (Finder even maps `/` to `:`).
    false
}

fn clean_file_extension(path: &Path) -> Option<String> {
    let file_name = path.file_name()?.to_str()?;
    // Strip trailing dots/spaces that Win32 ignores when resolving filenames (e.g. `payload.exe.`)
    let clean_name = file_name.trim_end_matches(['.', ' ']);
    let dot_idx = clean_name.rfind('.')?;
    Some(clean_name[dot_idx + 1..].to_ascii_lowercase())
}

fn is_dangerous_executable_path(path: &Path) -> bool {
    let ext = clean_file_extension(path);

    // macOS executable/installer bundles (`.app`, `.scptd`, `.workflow`, `.action`, `.pkg`,
    // `.mpkg`, `.prefpane`, `.saver`, `.service`, `.sparsebundle`) are directories on disk
    // and must be flagged before ordinary directories are skipped.
    if let Some(ref ext) = ext {
        if DANGEROUS_BUNDLE_EXTENSIONS.contains(&ext.as_str()) {
            return true;
        }
    }

    if path.is_dir() {
        return false;
    }

    if let Some(ref ext) = ext {
        if DANGEROUS_EXECUTABLE_EXTENSIONS.contains(&ext.as_str()) {
            return true;
        }
    }

    // On Unix/macOS, also catch extensionless Mach-O/ELF binaries and `chmod +x` scripts.
    // Restrict to extensionless regular files so documents on FAT32/exFAT/NTFS volumes or
    // extracted ZIPs (where `.pdf`/`.docx`/`.txt` mount with mode 0755) are not falsely flagged.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.extension().is_none_or(|ext| ext.is_empty()) {
            if let Ok(meta) = std::fs::metadata(path) {
                if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
                    return true;
                }
            }
        }
    }

    false
}

fn validate_external_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    let lower = trimmed.to_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
    {
        Ok(trimmed.to_string())
    } else {
        Err("Only http, https and mailto links can be opened".to_string())
    }
}

fn validate_local_path(path: &str, allow_executable: bool) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("File path is empty".to_string());
    }
    if attachments::is_network_or_unc_path(trimmed) {
        return Err("Network (UNC) paths cannot be opened for security reasons".to_string());
    }
    if has_ntfs_ads_colon(trimmed) {
        return Err("Alternate data stream (ADS) paths cannot be opened for security reasons".to_string());
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return Err("File or folder not found".to_string());
    }
    let resolved = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if !allow_executable
        && (is_dangerous_executable_path(p) || is_dangerous_executable_path(&resolved))
    {
        return Err(
            "EXECUTABLE_CONFIRMATION_REQUIRED: Opening an executable file requires user confirmation"
                .to_string(),
        );
    }
    Ok(trimmed.to_string())
}

#[tauri::command]
pub fn get_note(state: State<'_, AppState>, id: String) -> Result<NoteRecord, String> {
    state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Note not found".to_string())
}

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>) -> Result<Vec<NoteRecord>, String> {
    state.db.list_notes()
}

/// Full-text search over titles, tags and every tab (SQLite FTS5); returns matching note ids.
#[tauri::command]
pub fn search_notes(state: State<'_, AppState>, query: String) -> Result<Vec<String>, String> {
    state.db.search_note_ids(&query)
}

#[tauri::command]
pub fn list_note_summaries(state: State<'_, AppState>) -> Result<Vec<NoteSummary>, String> {
    state.db.list_note_summaries()
}

#[tauri::command]
pub fn list_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.db.list_tags()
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
    state.flush_window_geometry(&id);
    let mut record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Note not found".to_string())?;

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
        .ok_or_else(|| "Note not found".to_string())?;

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
    state.flush_window_geometry(&note_id);
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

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
    state.flush_window_geometry(&note_id);
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Ok(record);
    }

    let now = utc_now_iso();
    if let Some(tab) = record.tabs.iter_mut().find(|t| t.id == tab_id) {
        tab.title = trimmed.to_string();
        tab.updated_at = now.clone();
    } else {
        return Err("Tab not found".to_string());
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
    state.flush_window_geometry(&note_id);
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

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
    state.flush_window_geometry(&note_id);
    let mut record = state
        .db
        .get_note(&note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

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
    state.flush_window_geometry(&input.id);
    let mut record = state
        .db
        .get_note(&input.id)?
        .ok_or_else(|| "Note not found".to_string())?;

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

#[tauri::command]
pub fn update_note_tags(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    tags: Vec<String>,
) -> Result<NoteRecord, String> {
    let normalized = state.db.normalize_tags(tags);
    let now = utc_now_iso();
    state.db.update_note_tags(&id, &normalized, &now)?;

    let record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Note not found".to_string())?;

    windows::emit_note_updated(&app, &record);
    Ok(record)
}

#[tauri::command]
pub fn get_hub_theme(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state
        .db
        .get_setting(HUB_THEME_SETTING_KEY)?
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "amber".to_string()))
}

#[tauri::command]
pub fn set_hub_theme(state: State<'_, AppState>, color: String) -> Result<String, String> {
    let trimmed = color.trim().to_string();
    if trimmed.is_empty() {
        return Err("Invalid theme".to_string());
    }
    state.db.set_setting(HUB_THEME_SETTING_KEY, &trimmed)?;
    Ok(trimmed)
}

#[tauri::command]
pub fn get_app_locale(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state
        .db
        .get_setting(APP_LOCALE_SETTING_KEY)?
        .filter(|s| matches!(s.as_str(), "tr" | "en"))
        .unwrap_or_else(|| "tr".to_string()))
}

#[tauri::command]
pub fn set_app_locale(
    app: AppHandle,
    state: State<'_, AppState>,
    locale: String,
) -> Result<String, String> {
    let normalized = match locale.trim().to_ascii_lowercase().as_str() {
        "en" => "en".to_string(),
        "tr" => "tr".to_string(),
        _ => return Err("Unsupported language".to_string()),
    };
    state
        .db
        .set_setting(APP_LOCALE_SETTING_KEY, &normalized)?;
    tray::update_tray_locale(&app, &normalized);
    crate::update_macos_menu_locale(&app, &normalized);
    windows::update_hub_title(&app, &normalized);
    let _ = app.emit("settings:locale-changed", &normalized);
    Ok(normalized)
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
pub async fn dock_all_notes(app: AppHandle, side: Option<DockSide>) -> Result<usize, String> {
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
pub async fn set_note_collapsed(
    app: AppHandle,
    id: String,
    collapsed: bool,
) -> Result<NoteRecord, String> {
    windows::set_note_collapsed(&app, &id, collapsed)
}

#[tauri::command]
pub async fn set_note_docked(
    app: AppHandle,
    id: String,
    side: Option<DockSide>,
) -> Result<NoteRecord, String> {
    windows::set_note_docked(&app, &id, side)
}

/// Turns the calling note window's glass and shadow off (just before it fades into its
/// edge tab) or back on; `keep_shadow` turns only the glass off (while it folds or unfolds).
#[tauri::command]
pub fn set_note_window_glass(
    app: AppHandle,
    window: tauri::WebviewWindow,
    enabled: bool,
    keep_shadow: Option<bool>,
) {
    windows::set_note_window_glass(&app, &window, enabled, keep_shadow.unwrap_or(false));
}

#[tauri::command]
pub async fn set_note_dock_open(app: AppHandle, id: String, open: bool) -> Result<NoteRecord, String> {
    windows::set_note_dock_open(&app, &id, open)
}

#[tauri::command]
pub fn set_note_keep_open(
    app: AppHandle,
    id: String,
    keep_open: bool,
) -> Result<NoteRecord, String> {
    windows::set_note_keep_open(&app, &id, keep_open)
}

#[tauri::command]
pub fn set_note_obscured(
    app: AppHandle,
    id: String,
    obscured: bool,
) -> Result<NoteRecord, String> {
    windows::set_note_obscured(&app, &id, obscured)
}

/// Closes (hides) a note window from the note itself. Notes marked "keep open" refuse;
/// archive and trash still close them through `windows::close_note_window` directly.
#[tauri::command]
pub fn close_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    if let Some(note) = state.db.get_note(&id)? {
        if note.window.keep_open {
            return Err("Note is kept open; turn off keep-open first".to_string());
        }
    }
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
    state.flush_window_geometry(&id);
    let mut record = state
        .db
        .get_note(&id)?
        .ok_or_else(|| "Note not found".to_string())?;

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
        .ok_or_else(|| "Note not found".to_string())?;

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
pub fn open_external_path(
    app: AppHandle,
    path: String,
    allow_executable: Option<bool>,
) -> Result<(), String> {
    let validated = validate_local_path(&path, allow_executable.unwrap_or(false))?;
    app.opener()
        .open_path(validated, None::<&str>)
        .map_err(|e| format!("Failed to open file: {e}"))
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let validated = validate_external_url(&url)?;
    app.opener()
        .open_url(validated, None::<&str>)
        .map_err(|e| format!("Failed to open link: {e}"))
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
            let is_en = state.db.get_app_locale() == "en";
            let mut md = String::from(if is_en {
                "# Stash Notes\n\n"
            } else {
                "# Stash Notları\n\n"
            });
            let untitled = if is_en { "Untitled Note" } else { "Başlıksız Not" };
            for note in &notes {
                let heading = if note.title.trim().is_empty() {
                    untitled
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
    std::fs::write(&file_path, payload).map_err(|e| format!("Export failed: {e}"))?;

    Ok(file_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn import_notes_json(
    app: AppHandle,
    state: State<'_, AppState>,
    json_content: String,
) -> Result<usize, String> {
    let mut imported: Vec<NoteRecord> = serde_json::from_str(&json_content)
        .map_err(|e| format!("Invalid JSON backup file: {e}"))?;

    let locale = state.db.get_app_locale();
    // Imported spellings are matched against existing tags (and earlier imported notes)
    // so a backup made under the other UI locale does not split tags in two.
    let mut known_tags = state.db.list_tags().unwrap_or_default();
    for note in &mut imported {
        if note.id.trim().is_empty() {
            note.id = Uuid::new_v4().to_string();
        }
        let normalized = normalize_tags_for_locale(std::mem::take(&mut note.tags), &locale);
        note.tags = canonicalize_tags(normalized, &known_tags);
        known_tags.extend(note.tags.iter().cloned());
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
        windows::emit_note_updated_only(&app, note);
    }
    if count > 0 {
        windows::emit_notes_changed(&app);
    }
    Ok(count)
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|e| format!("Failed to read autostart state: {e}"))
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Failed to enable autostart: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Failed to disable autostart: {e}"))?;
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

/// The tabs an edge rail window shows.
#[tauri::command]
pub fn get_rail_tabs(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Option<windows::rail::RailSnapshot> {
    windows::rail::rail_snapshot(&app, window.label())
}

#[tauri::command]
pub fn set_rail_interacting(app: AppHandle, window: tauri::WebviewWindow, active: bool) {
    windows::rail::set_rail_interacting(&app, window.label(), active);
}

#[tauri::command]
pub fn move_rail_tab(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    offset: f64,
) -> Result<(), String> {
    windows::rail::move_rail_tab(&app, window.label(), &id, offset)
}

#[tauri::command]
pub fn reveal_window(app: AppHandle, window: tauri::WebviewWindow) -> bool {
    windows::reveal_window(&app, &window)
}

#[tauri::command]
pub async fn capture_clipboard_note(app: AppHandle) -> Result<NoteRecord, String> {
    clipboard::capture_clipboard_to_note(&app)
}

#[tauri::command]
pub fn open_backups_folder(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let _ = backups::run_daily_backup(&state.db, &state.backups_dir);
    std::fs::create_dir_all(&state.backups_dir)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;
    let path_str = state.backups_dir.to_string_lossy().to_string();
    app.opener()
        .open_path(path_str.clone(), None::<&str>)
        .map_err(|e| format!("Failed to open backups folder: {e}"))?;
    Ok(path_str)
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
    fn local_path_validation_rejects_unc_ads_trailing_dots_and_unconfirmed_executables() {
        assert!(validate_local_path("\\\\evil\\share\\payload.exe", false).is_err());
        assert!(validate_local_path("//evil/share/payload.exe", false).is_err());
        assert!(validate_local_path("\\/evil\\share\\payload.exe", false).is_err());
        assert!(validate_local_path("/\\evil/share/payload.exe", false).is_err());
        assert!(validate_local_path("C:\\Temp\\payload.exe::$DATA", false).is_err());
        assert!(validate_local_path("", false).is_err());
        assert!(validate_local_path("C:\\nonexistent\\path\\file.txt", false).is_err());

        // Trailing-dot & dotfile executable detection
        assert!(is_dangerous_executable_path(Path::new("C:\\Downloads\\payload.exe.")));
        assert!(is_dangerous_executable_path(Path::new("C:\\Temp\\.bat")));
        assert!(is_dangerous_executable_path(Path::new("C:\\Downloads\\script.py")));
        assert!(!is_dangerous_executable_path(Path::new("C:\\Downloads\\exe")));

        let temp_txt = std::env::temp_dir().join(format!("stash-path-test-{}.txt", Uuid::new_v4()));
        std::fs::write(&temp_txt, b"ok").unwrap();
        assert!(validate_local_path(&temp_txt.to_string_lossy(), false).is_ok());
        let _ = std::fs::remove_file(&temp_txt);

        // Dangerous shell/executable extension requires explicit confirmation
        let temp_cpl = std::env::temp_dir().join(format!("stash-path-test-{}.cpl", Uuid::new_v4()));
        std::fs::write(&temp_cpl, b"fake").unwrap();
        assert!(validate_local_path(&temp_cpl.to_string_lossy(), false).is_err());
        assert!(validate_local_path(&temp_cpl.to_string_lossy(), true).is_ok());
        let _ = std::fs::remove_file(&temp_cpl);
    }

    #[test]
    fn macos_bundles_scripts_and_unix_executables_require_confirmation() {
        let root = std::env::temp_dir().join(format!("stash-macos-sec-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();

        // Ordinary directory is allowed without confirmation
        let normal_dir = root.join("documents");
        std::fs::create_dir_all(&normal_dir).unwrap();
        assert!(!is_dangerous_executable_path(&normal_dir));
        assert!(validate_local_path(&normal_dir.to_string_lossy(), false).is_ok());

        // macOS executable bundles are directories on disk and MUST still be flagged
        for bundle_name in [
            "Evil.app",
            "Helper.scptd",
            "Auto.workflow",
            "Run.action",
            "Installer.pkg",
            "Suite.mpkg",
            "Settings.prefpane",
            "Screen.saver",
            "Quick.service",
            "Vault.sparsebundle",
        ] {
            let bundle_dir = root.join(bundle_name);
            std::fs::create_dir_all(&bundle_dir).unwrap();
            assert!(
                is_dangerous_executable_path(&bundle_dir),
                "{bundle_name} directory bundle must be flagged"
            );
            let err = validate_local_path(&bundle_dir.to_string_lossy(), false).unwrap_err();
            assert!(
                err.starts_with("EXECUTABLE_CONFIRMATION_REQUIRED:"),
                "{bundle_name} error must start with EXECUTABLE_CONFIRMATION_REQUIRED:, got: {err}"
            );
            assert!(validate_local_path(&bundle_dir.to_string_lossy(), true).is_ok());
        }

        // macOS script, installer, disk image, profile, and web/file-location extensions
        for file_name in [
            "run.command",
            "deploy.sh",
            "init.bash",
            "env.zsh",
            "legacy.csh",
            "legacy.tcsh",
            "script.ksh",
            "prompt.fish",
            "disk.dmg",
            "archive.sparseimage",
            "master.cdr",
            "raw.img",
            "macro.scpt",
            "macro.applescript",
            "profile.terminal",
            "profile.mobileconfig",
            "helper.tool",
            "site.webloc",
            "mail.inetloc",
            "shortcut.fileloc",
            "libfoo.dylib",
        ] {
            let f = root.join(file_name);
            std::fs::write(&f, b"echo hi").unwrap();
            assert!(
                is_dangerous_executable_path(&f),
                "{file_name} must be flagged as dangerous"
            );
            let err = validate_local_path(&f.to_string_lossy(), false).unwrap_err();
            assert!(
                err.starts_with("EXECUTABLE_CONFIRMATION_REQUIRED:"),
                "{file_name} error must start with EXECUTABLE_CONFIRMATION_REQUIRED:, got: {err}"
            );
            assert!(validate_local_path(&f.to_string_lossy(), true).is_ok());
        }

        // Unix executable bit (+x) catches extensionless binaries & scripts without
        // falsely flagging regular documents (.pdf, .docx, .txt) mounted with 0755 on FAT/exFAT/NTFS
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let exec_bin = root.join("extensionless-tool");
            std::fs::write(&exec_bin, b"#!/bin/sh\necho hi\n").unwrap();
            let mut perms = std::fs::metadata(&exec_bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&exec_bin, perms).unwrap();
            assert!(is_dangerous_executable_path(&exec_bin));
            let err = validate_local_path(&exec_bin.to_string_lossy(), false).unwrap_err();
            assert!(
                err.starts_with("EXECUTABLE_CONFIRMATION_REQUIRED:"),
                "extensionless +x error must start with EXECUTABLE_CONFIRMATION_REQUIRED:, got: {err}"
            );
            assert!(validate_local_path(&exec_bin.to_string_lossy(), true).is_ok());

            // A trailing-dot `chmod +x` file (where Path::extension() is Some("")) MUST also be caught
            let trailing_dot_exec = root.join("payload.");
            std::fs::write(&trailing_dot_exec, b"#!/bin/sh\necho hi\n").unwrap();
            let mut perms = std::fs::metadata(&trailing_dot_exec).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&trailing_dot_exec, perms).unwrap();
            assert!(is_dangerous_executable_path(&trailing_dot_exec));
            let err = validate_local_path(&trailing_dot_exec.to_string_lossy(), false).unwrap_err();
            assert!(
                err.starts_with("EXECUTABLE_CONFIRMATION_REQUIRED:"),
                "trailing-dot +x error must start with EXECUTABLE_CONFIRMATION_REQUIRED:, got: {err}"
            );
            assert!(validate_local_path(&trailing_dot_exec.to_string_lossy(), true).is_ok());

            // A .pdf with mode 0755 (common on FAT32/exFAT/NTFS USB drives & extracted ZIPs)
            // MUST be allowed without confirmation
            let exec_pdf = root.join("report.pdf");
            std::fs::write(&exec_pdf, b"%PDF-1.7\n").unwrap();
            let mut perms = std::fs::metadata(&exec_pdf).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&exec_pdf, perms).unwrap();
            assert!(!is_dangerous_executable_path(&exec_pdf));
            assert!(validate_local_path(&exec_pdf.to_string_lossy(), false).is_ok());

            let non_exec = root.join("plain-readme");
            std::fs::write(&non_exec, b"hello").unwrap();
            let mut perms = std::fs::metadata(&non_exec).unwrap().permissions();
            perms.set_mode(0o644);
            std::fs::set_permissions(&non_exec, perms).unwrap();
            assert!(!is_dangerous_executable_path(&non_exec));
            assert!(validate_local_path(&non_exec.to_string_lossy(), false).is_ok());

            // POSIX filenames containing `:` are legal on macOS/Linux (not NTFS ADS)
            let colon_txt = root.join("notes-10:30.txt");
            std::fs::write(&colon_txt, b"meeting").unwrap();
            assert!(validate_local_path(&colon_txt.to_string_lossy(), false).is_ok());

            // A POSIX filename with `:` AND a dangerous extension is still caught
            let colon_sh = root.join("foo:bar.sh");
            std::fs::write(&colon_sh, b"echo hi").unwrap();
            let err = validate_local_path(&colon_sh.to_string_lossy(), false).unwrap_err();
            assert!(err.starts_with("EXECUTABLE_CONFIRMATION_REQUIRED:"));
            assert!(validate_local_path(&colon_sh.to_string_lossy(), true).is_ok());
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn normalize_tags_handles_turkish_chars_and_char_length_limit() {
        let tags = normalize_tags_for_locale(
            vec![
                " #İş ".to_string(),
                "iş".to_string(),
                "#Işık".to_string(),
                "ışık".to_string(),
                "öğretmen-görüşmeleri-planı".to_string(), // 26 Turkish chars (>28 UTF-8 bytes) -> MUST be kept!
                "çok-uzun-türkçe-etiket-karakter-sınırı".to_string(), // >28 chars -> dropped
                "   ".to_string(),
                "#".to_string(),
            ],
            "tr",
        );
        assert_eq!(
            tags,
            vec![
                "iş".to_string(),
                "ışık".to_string(),
                "öğretmen-görüşmeleri-planı".to_string(),
            ]
        );

        let en_tags =
            normalize_tags_for_locale(vec!["#IDEAS".to_string(), "ideas".to_string()], "en");
        assert_eq!(en_tags, vec!["ideas".to_string()]);
    }
}
