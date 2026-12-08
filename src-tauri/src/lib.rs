mod attachments;
mod commands;
mod db;
mod models;
mod reminders;
mod shortcuts;
mod state;
mod tray;
mod windows;

use std::sync::atomic::Ordering;

use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

use db::Database;
use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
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
        ])
        .setup(|app| {
            let app_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Uygulama veri klasörü alınamadı: {e}"))?;

            let database = Database::init(&app_dir.join("stash.db"))?;
            let attachments_dir = app_dir.join("attachments");
            app.manage(AppState::new(database, attachments_dir));

            tray::setup_tray(app)?;
            shortcuts::setup_shortcuts(app);
            reminders::start_reminder_loop(app.handle().clone());

            let _ = windows::restore_open_windows(app.handle());

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Stash başlatılırken hata oluştu");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                // Keep Stash alive in the System Tray when the last window closes
                api.prevent_exit();
            } else if let Some(state) = app_handle.try_state::<AppState>() {
                state.is_exiting.store(true, Ordering::SeqCst);
            }
        }
    });
}
