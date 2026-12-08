mod attachments;
mod backups;
mod clipboard;
mod commands;
mod db;
mod models;
mod reminders;
mod shortcuts;
mod state;
mod tray;
mod windows;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

use db::Database;
use state::AppState;

/// Resolves `%APPDATA%/Stash` and performs a one-time non-destructive migration
/// from the legacy `%APPDATA%/com.stash.stickynotes` directory if present.
fn resolve_and_migrate_data_dir(app: &tauri::App) -> Result<PathBuf, String> {
    let legacy_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Uygulama veri klasörü alınamadı: {e}"))?;

    let stash_dir = app
        .path()
        .data_dir()
        .map(|base| base.join("Stash"))
        .unwrap_or_else(|_| legacy_dir.clone());

    std::fs::create_dir_all(&stash_dir)
        .map_err(|e| format!("Stash veri klasörü oluşturulamadı: {e}"))?;

    migrate_legacy_data_if_needed(&legacy_dir, &stash_dir);
    Ok(stash_dir)
}

fn migrate_legacy_data_if_needed(legacy_dir: &Path, target_dir: &Path) {
    if legacy_dir == target_dir {
        return;
    }
    let legacy_db = legacy_dir.join("stash.db");
    let target_db = target_dir.join("stash.db");
    if !legacy_db.exists() || target_db.exists() {
        return;
    }

    for suffix in ["stash.db", "stash.db-wal"] {
        let src = legacy_dir.join(suffix);
        if src.is_file() {
            let _ = std::fs::copy(&src, target_dir.join(suffix));
        }
    }

    let legacy_attachments = legacy_dir.join("attachments");
    if legacy_attachments.is_dir() {
        let target_attachments = target_dir.join("attachments");
        let _ = std::fs::create_dir_all(&target_attachments);
        if let Ok(entries) = std::fs::read_dir(&legacy_attachments) {
            for entry in entries.flatten() {
                let src = entry.path();
                if src.is_file() {
                    if let Some(name) = src.file_name() {
                        let dst = target_attachments.join(name);
                        if !dst.exists() {
                            let _ = std::fs::copy(&src, dst);
                        }
                    }
                }
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let handle = app.clone();
            std::thread::spawn(move || {
                let mut focused_any = false;
                for (label, win) in handle.webview_windows() {
                    if label.starts_with("note-") || label == "hub" {
                        let _ = win.unminimize();
                        let _ = win.show();
                        let _ = win.set_focus();
                        focused_any = true;
                    }
                }
                if !focused_any {
                    let _ = windows::show_all_notes(&handle);
                }
            });
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_note,
            commands::list_notes,
            commands::list_note_summaries,
            commands::list_tags,
            commands::create_note,
            commands::open_note,
            commands::update_tab_content,
            commands::add_note_tab,
            commands::rename_note_tab,
            commands::delete_note_tab,
            commands::set_active_tab,
            commands::update_note_style,
            commands::update_note_tags,
            commands::get_hub_theme,
            commands::set_hub_theme,
            commands::get_app_locale,
            commands::set_app_locale,
            commands::apply_bulk_note_style,
            commands::dock_all_notes,
            commands::set_note_pinned,
            commands::set_note_locked,
            commands::set_note_collapsed,
            commands::set_note_docked,
            commands::close_note,
            commands::set_note_archived,
            commands::move_note_to_trash,
            commands::restore_note_from_trash,
            commands::delete_note_permanently,
            commands::empty_trash,
            commands::set_note_reminder,
            commands::save_pasted_image,
            commands::copy_dropped_image,
            commands::open_external_path,
            commands::open_external_url,
            commands::export_notes,
            commands::import_notes_json,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
            commands::show_all_notes,
            commands::hide_all_notes,
            commands::open_hub,
            commands::capture_clipboard_note,
            commands::open_backups_folder,
        ])
        .setup(|app| {
            let app_dir = resolve_and_migrate_data_dir(app)?;

            let database = Database::init(&app_dir.join("stash.db"))?;
            let attachments_dir = app_dir.join("attachments");
            let backups_dir = app_dir.join("backups");
            app.manage(AppState::new(database, attachments_dir, backups_dir));

            tray::setup_tray(app)?;
            shortcuts::setup_shortcuts(app);
            windows::start_geometry_flush_loop(app.handle().clone());
            reminders::start_reminder_loop(app.handle().clone());
            backups::start_backup_loop(app.handle().clone());

            let _ = windows::restore_open_windows(app.handle());

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Stash başlatılırken hata oluştu");

    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                // Keep Stash alive in the System Tray when the last window closes
                api.prevent_exit();
            } else if let Some(state) = app_handle.try_state::<AppState>() {
                state.is_exiting.store(true, Ordering::SeqCst);
                state.flush_all_window_geometry();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.flush_all_window_geometry();
            }
        }
        _ => {}
    });
}
