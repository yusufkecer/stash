mod attachments;
mod backups;
mod clipboard;
mod commands;
mod db;
mod models;
mod notify_identity;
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

const MIGRATION_MARKER: &str = "migrated.ok";

/// Resolves `%APPDATA%/Stash` and performs a reliable, atomic one-time migration
/// from the legacy `%APPDATA%/com.stash.stickynotes` directory if present.
fn resolve_and_migrate_data_dir(app: &tauri::App) -> Result<PathBuf, String> {
    let legacy_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve legacy app data directory: {e}"))?;

    let stash_dir = app
        .path()
        .data_dir()
        .map(|base| base.join("Stash"))
        .unwrap_or_else(|_| legacy_dir.clone());

    std::fs::create_dir_all(&stash_dir)
        .map_err(|e| format!("Failed to create Stash data directory: {e}"))?;

    // A migration problem must never keep the app from starting: the marker is only written
    // after a complete migration, so whatever failed here is retried on the next launch.
    match migrate_legacy_data_if_needed(&legacy_dir, &stash_dir) {
        Ok(()) => Ok(stash_dir),
        Err(err) if err.database_ready => {
            eprintln!(
                "Legacy attachment migration incomplete (will retry on next launch): {}",
                err.message
            );
            Ok(stash_dir)
        }
        Err(err) => {
            // The database could not be copied: keep using the legacy directory for this
            // session (it is inside the `$APPDATA` asset scope) instead of starting empty.
            eprintln!(
                "Legacy database migration failed; using the legacy data directory for this session (will retry on next launch): {}",
                err.message
            );
            Ok(legacy_dir)
        }
    }
}

#[derive(Debug)]
struct MigrationError {
    /// `true` when `stash.db` is fully in place in the target directory and only
    /// attachment copying failed; `false` when the target has no usable database.
    database_ready: bool,
    message: String,
}

impl MigrationError {
    fn database(message: String) -> Self {
        Self {
            database_ready: false,
            message,
        }
    }

    fn attachments(message: String) -> Self {
        Self {
            database_ready: true,
            message,
        }
    }
}

fn copy_file_atomic(src: &Path, dst: &Path) -> Result<(), String> {
    let tmp = dst.with_extension(format!("mig-{}.tmp", uuid::Uuid::new_v4()));
    std::fs::copy(src, &tmp)
        .map_err(|e| format!("Failed to copy {} to temp file: {e}", src.display()))?;
    if let Err(err) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Failed to finalize {}: {err}", dst.display()));
    }
    Ok(())
}

/// Copies `stash.db` (and its WAL, if any) as one unit: if any part fails, every
/// already-copied part is removed so the next launch retries from a clean state
/// instead of finding a half-migrated database.
fn copy_legacy_database(legacy_dir: &Path, target_dir: &Path) -> Result<(), String> {
    let legacy_db = legacy_dir.join("stash.db");
    // Checkpoint legacy WAL cleanly if possible so stash.db holds all committed pages
    if let Ok(conn) = rusqlite::Connection::open(&legacy_db) {
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    let parts = ["stash.db", "stash.db-wal"];
    let mut copied = Vec::new();
    for part in parts {
        let src = legacy_dir.join(part);
        if part != "stash.db" && !src.is_file() {
            continue;
        }
        let dst = target_dir.join(part);
        if let Err(err) = copy_file_atomic(&src, &dst) {
            for done in &copied {
                let _ = std::fs::remove_file(done);
            }
            return Err(err);
        }
        copied.push(dst);
    }
    Ok(())
}

/// Copies every legacy attachment that is missing from the target. One unreadable file
/// does not stop the others; the first error is reported so the marker is not written.
fn copy_legacy_attachments(legacy_dir: &Path, target_dir: &Path) -> Result<(), String> {
    let legacy_attachments = legacy_dir.join("attachments");
    if !legacy_attachments.is_dir() {
        return Ok(());
    }
    let target_attachments = target_dir.join("attachments");
    std::fs::create_dir_all(&target_attachments)
        .map_err(|e| format!("Failed to create target attachments dir: {e}"))?;
    let entries = std::fs::read_dir(&legacy_attachments)
        .map_err(|e| format!("Failed to read legacy attachments dir: {e}"))?;

    let mut first_error: Option<String> = None;
    for entry in entries {
        let result = entry
            .map_err(|e| format!("Failed to read attachment entry: {e}"))
            .and_then(|entry| {
                let src = entry.path();
                if !src.is_file() {
                    return Ok(());
                }
                let Some(name) = src.file_name() else {
                    return Ok(());
                };
                let dst = target_attachments.join(name);
                if dst.exists() {
                    return Ok(());
                }
                copy_file_atomic(&src, &dst)
            });
        if let Err(err) = result {
            if first_error.is_none() {
                first_error = Some(err);
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn migrate_legacy_data_if_needed(
    legacy_dir: &Path,
    target_dir: &Path,
) -> Result<(), MigrationError> {
    let marker = target_dir.join(MIGRATION_MARKER);
    if legacy_dir == target_dir || marker.exists() {
        return Ok(());
    }

    let legacy_db = legacy_dir.join("stash.db");
    let target_db = target_dir.join("stash.db");

    if !legacy_db.exists() {
        let _ = std::fs::write(&marker, b"ok");
        return Ok(());
    }

    if !target_db.exists() {
        copy_legacy_database(legacy_dir, target_dir).map_err(MigrationError::database)?;
    }

    copy_legacy_attachments(legacy_dir, target_dir).map_err(MigrationError::attachments)?;

    std::fs::write(&marker, b"ok")
        .map_err(|e| MigrationError::attachments(format!("Failed to write migration marker: {e}")))?;
    Ok(())
}

/// Settings key holding the version of Stash that last started.
const LAST_RUN_VERSION_KEY: &str = "last_run_version";

/// Whether this start is the first one after Stash was updated. Records this version,
/// so the next start is an ordinary one.
fn first_start_after_update(app: &tauri::App) -> bool {
    let version = app.package_info().version.to_string();
    let state = app.state::<AppState>();
    let previous = state.db.get_setting(LAST_RUN_VERSION_KEY).ok().flatten();
    let has_notes = state.db.count_notes().map_or(false, |count| count > 0);
    let _ = state.db.set_setting(LAST_RUN_VERSION_KEY, &version);
    is_update(previous.as_deref(), &version, has_notes)
}

/// Another version ran before this one. With no version recorded, notes already in the
/// database mean an older Stash (from before versions were recorded) used it; none means
/// a fresh install.
fn is_update(previous: Option<&str>, current: &str, has_notes: bool) -> bool {
    match previous {
        Some(previous) => previous != current,
        None => has_notes,
    }
}

/// Gracefully terminates Stash from either the system tray/menu bar Quit item or the macOS
/// application menu (`Cmd+Q`), preserving open-note session state and flushing window geometry.
pub(crate) fn quit_app(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.is_exiting.store(true, Ordering::SeqCst);
        state.flush_all_window_geometry();
    }
    app.exit(0);
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_menu_labels(locale: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    if locale == "en" {
        ("Stash", "Quit Stash", "Edit", "Window")
    } else {
        ("Stash", "Stash'ten Çık", "Düzenle", "Pencere")
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn build_macos_menu<R: tauri::Runtime, M: Manager<R>>(
    manager: &M,
    locale: &str,
) -> tauri::Result<tauri::menu::Menu<R>> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let (app_title, quit_title, edit_title, window_title) = macos_menu_labels(locale);

    let about = PredefinedMenuItem::about(manager, None, None)?;
    let sep_app_1 = PredefinedMenuItem::separator(manager)?;
    let hide = PredefinedMenuItem::hide(manager, None)?;
    let hide_others = PredefinedMenuItem::hide_others(manager, None)?;
    let show_all = PredefinedMenuItem::show_all(manager, None)?;
    let sep_app_2 = PredefinedMenuItem::separator(manager)?;
    let app_quit = MenuItem::with_id(manager, "app_quit", quit_title, true, Some("CmdOrCtrl+Q"))?;

    let app_submenu = Submenu::with_items(
        manager,
        app_title,
        true,
        &[
            &about,
            &sep_app_1,
            &hide,
            &hide_others,
            &show_all,
            &sep_app_2,
            &app_quit,
        ],
    )?;

    let undo = PredefinedMenuItem::undo(manager, None)?;
    let redo = PredefinedMenuItem::redo(manager, None)?;
    let sep_edit = PredefinedMenuItem::separator(manager)?;
    let cut = PredefinedMenuItem::cut(manager, None)?;
    let copy = PredefinedMenuItem::copy(manager, None)?;
    let paste = PredefinedMenuItem::paste(manager, None)?;
    let select_all = PredefinedMenuItem::select_all(manager, None)?;

    let edit_submenu = Submenu::with_items(
        manager,
        edit_title,
        true,
        &[&undo, &redo, &sep_edit, &cut, &copy, &paste, &select_all],
    )?;

    let close_window = PredefinedMenuItem::close_window(manager, None)?;
    let window_submenu = Submenu::with_items(manager, window_title, true, &[&close_window])?;

    Menu::with_items(manager, &[&app_submenu, &edit_submenu, &window_submenu])
}

/// Builds and attaches the native macOS application menu bar.
///
/// - **App menu ("Stash")**: standard macOS Hide/About items plus a custom `Cmd+Q` item wired
///   to `quit_app` so exiting sets `is_exiting = true` and preserves open notes across restarts.
/// - **Edit menu ("Edit" / "Düzenle")**: standard predefined items required for `Cmd+C/V/X/A/Z` in WKWebView.
/// - **Window menu ("Window" / "Pencere")**: `Cmd+W` Close Window (deliberately omitting Minimize so `Cmd+M`
///   is not intercepted by macOS).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn setup_macos_menu(app: &tauri::App) -> tauri::Result<()> {
    let locale = app
        .try_state::<AppState>()
        .map(|s| s.db.get_app_locale())
        .unwrap_or_else(|| "tr".to_string());
    let menu = build_macos_menu(app, &locale)?;
    app.set_menu(menu)?;
    app.on_menu_event(|app_handle, event| {
        if event.id() == "app_quit" {
            quit_app(app_handle);
        }
    });
    Ok(())
}

pub(crate) fn update_macos_menu_locale(app: &tauri::AppHandle, locale: &str) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(menu) = build_macos_menu(app, locale) {
            let _ = app.set_menu(menu);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, locale);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let handle = app.clone();
            // Starting Stash again only brings up the Hub (like a tray click): notes are
            // opened from there one by one, never all at once by accident
            std::thread::spawn(move || {
                let _ = windows::open_hub_window(&handle);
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
            commands::search_notes,
            commands::get_rail_tabs,
            commands::set_rail_interacting,
            commands::move_rail_tab,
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
            commands::set_note_keep_open,
            commands::set_note_obscured,
            commands::set_note_dock_open,
            commands::set_note_window_glass,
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
            commands::reveal_window,
            commands::capture_clipboard_note,
            commands::open_backups_folder,
        ])
        .setup(|app| {
            let app_dir = resolve_and_migrate_data_dir(app)?;
            // WebView data now lives in %LOCALAPPDATA%\Stash: drop the old identifier folder
            windows::remove_legacy_webview_dir(app.handle());

            // Make reminder toasts visible even for a portable, non-installed stash.exe
            {
                let identifier = app.config().identifier.clone();
                let icon_dir = app_dir.clone();
                std::thread::spawn(move || {
                    notify_identity::register_notification_identity(
                        &identifier,
                        "Stash",
                        &icon_dir,
                    );
                });
            }

            let database = Database::init(&app_dir.join("stash.db"))?;
            let attachments_dir = app_dir.join("attachments");
            let backups_dir = app_dir.join("backups");
            app.manage(AppState::new(database, attachments_dir, backups_dir));
            app.manage(windows::rail::RailState::default());

            #[cfg(target_os = "macos")]
            setup_macos_menu(app)?;

            tray::setup_tray(app)?;
            shortcuts::setup_shortcuts(app);
            windows::start_geometry_flush_loop(app.handle().clone());
            windows::rail::start_rail_loop(app.handle().clone());
            reminders::start_reminder_loop(app.handle().clone());
            backups::start_backup_loop(app.handle().clone());

            // Sign-in autostart points at this copy of Stash: a new setup installs it in
            // another folder than an older stash.exe, and a moved stash.exe changes its path.
            // Windows-only: on macOS 13+, rewriting the LaunchAgent on every launch repeatedly
            // triggers the "Background Items Added" system notification.
            #[cfg(all(target_os = "windows", not(debug_assertions)))]
            {
                use tauri_plugin_autostart::ManagerExt;
                let autostart = app.autolaunch();
                if autostart.is_enabled().unwrap_or(false) {
                    let _ = autostart.enable();
                }
            }

            // The autostart entry passes --autostart; a double click on stash.exe does not.
            // The first start of a new version (the setup's "run Stash" at the end, or the
            // new stash.exe) brings the open notes back like a sign-in does.
            let launched_by_hand = !std::env::args().any(|arg| arg == "--autostart");
            let just_updated = first_start_after_update(app);
            let _ = windows::restore_open_windows(app.handle(), launched_by_hand && !just_updated);

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Failed to start Stash");

    app.run(|app_handle, event| match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows: _,
            ..
        } => {
            // Clicking the Dock icon or re-launching from Spotlight brings up the Hub
            // (matching the single-instance handler on Windows).
            let handle = app_handle.clone();
            std::thread::spawn(move || {
                let _ = windows::open_hub_window(&handle);
            });
        }
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            let is_exiting = app_handle
                .try_state::<AppState>()
                .map_or(false, |s| s.is_exiting.load(Ordering::SeqCst));
            if is_exiting {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.flush_all_window_geometry();
                }
            } else if code.is_none() {
                // Keep Stash alive in the System Tray / Menu Bar when the last window closes
                api.prevent_exit();
            } else if let Some(state) = app_handle.try_state::<AppState>() {
                state.is_exiting.store(true, Ordering::SeqCst);
                state.flush_all_window_geometry();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.is_exiting.store(true, Ordering::SeqCst);
                state.flush_all_window_geometry();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod migration_tests {
    use super::*;

    #[test]
    fn macos_menu_labels_match_locale() {
        assert_eq!(
            macos_menu_labels("en"),
            ("Stash", "Quit Stash", "Edit", "Window")
        );
        assert_eq!(
            macos_menu_labels("tr"),
            ("Stash", "Stash'ten Çık", "Düzenle", "Pencere")
        );
    }

    fn temp_dirs(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("stash-mig-{tag}-{}", uuid::Uuid::new_v4()));
        let legacy = root.join("legacy");
        let target = root.join("target");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        (legacy, target)
    }

    #[test]
    fn only_an_update_restores_the_open_notes() {
        // Updated, or an older Stash without a recorded version used this database
        assert!(is_update(Some("0.3.0"), "0.3.1", true));
        assert!(is_update(None, "0.3.0", true));
        // A fresh install, and an ordinary start of the same version
        assert!(!is_update(None, "0.3.0", false));
        assert!(!is_update(Some("0.3.0"), "0.3.0", true));
    }

    #[test]
    fn copies_database_and_attachments_then_writes_marker() {
        let (legacy, target) = temp_dirs("ok");
        std::fs::write(legacy.join("stash.db"), b"db").unwrap();
        std::fs::create_dir_all(legacy.join("attachments")).unwrap();
        std::fs::write(legacy.join("attachments").join("a.png"), b"img").unwrap();

        migrate_legacy_data_if_needed(&legacy, &target).expect("migration succeeds");

        assert_eq!(std::fs::read(target.join("stash.db")).unwrap(), b"db");
        assert_eq!(
            std::fs::read(target.join("attachments").join("a.png")).unwrap(),
            b"img"
        );
        assert!(target.join(MIGRATION_MARKER).exists());
        let _ = std::fs::remove_dir_all(legacy.parent().unwrap());
    }

    #[test]
    fn database_failure_leaves_no_partial_target_and_no_marker() {
        let (legacy, target) = temp_dirs("dbfail");
        // A directory named stash.db exists but cannot be copied as a file
        std::fs::create_dir_all(legacy.join("stash.db")).unwrap();

        let err = migrate_legacy_data_if_needed(&legacy, &target).unwrap_err();
        assert!(!err.database_ready);
        assert!(!target.join("stash.db").exists());
        assert!(!target.join(MIGRATION_MARKER).exists());
        let _ = std::fs::remove_dir_all(legacy.parent().unwrap());
    }

    #[test]
    fn attachment_failure_keeps_database_and_retries_later() {
        let (legacy, target) = temp_dirs("attfail");
        std::fs::write(legacy.join("stash.db"), b"db").unwrap();
        std::fs::create_dir_all(legacy.join("attachments")).unwrap();
        std::fs::write(legacy.join("attachments").join("a.png"), b"img").unwrap();
        // A regular file where the attachments directory should be makes create_dir_all fail
        std::fs::write(target.join("attachments"), b"not a dir").unwrap();

        let err = migrate_legacy_data_if_needed(&legacy, &target).unwrap_err();
        assert!(err.database_ready);
        assert_eq!(std::fs::read(target.join("stash.db")).unwrap(), b"db");
        assert!(!target.join(MIGRATION_MARKER).exists());

        // Once the obstacle is gone, the next launch finishes the job and writes the marker
        std::fs::remove_file(target.join("attachments")).unwrap();
        migrate_legacy_data_if_needed(&legacy, &target).expect("retry succeeds");
        assert!(target.join("attachments").join("a.png").exists());
        assert!(target.join(MIGRATION_MARKER).exists());
        let _ = std::fs::remove_dir_all(legacy.parent().unwrap());
    }
}
