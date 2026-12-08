use std::sync::atomic::Ordering;

use tauri::{
    menu::{MenuBuilder, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, Manager,
};

use crate::clipboard;
use crate::state::AppState;
use crate::windows;

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let new_note = MenuItem::with_id(app, "new_note", "Yeni Not (Ctrl+Shift+N)", true, None::<&str>)?;
    let clip_note = MenuItem::with_id(
        app,
        "clip_note",
        "Panodan Not Oluştur (Ctrl+Alt+V)",
        true,
        None::<&str>,
    )?;
    let open_hub = MenuItem::with_id(app, "open_hub", "Not Yöneticisi (Hub)", true, None::<&str>)?;
    let show_all = MenuItem::with_id(app, "show_all", "Tüm Notları Göster", true, None::<&str>)?;
    let hide_all = MenuItem::with_id(app, "hide_all", "Tüm Notları Gizle", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;

    let menu = MenuBuilder::new(app)
        .item(&new_note)
        .item(&clip_note)
        .item(&open_hub)
        .separator()
        .item(&show_all)
        .item(&hide_all)
        .separator()
        .item(&quit)
        .build()?;

    let mut builder = TrayIconBuilder::with_id("stash-tray")
        .tooltip("Stash — Yapışkan Notlar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "new_note" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = windows::create_and_open_note(&handle);
                });
            }
            "clip_note" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = clipboard::capture_clipboard_to_note(&handle);
                });
            }
            "open_hub" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = windows::open_hub_window(&handle);
                });
            }
            "show_all" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = windows::show_all_notes(&handle);
                });
            }
            "hide_all" => {
                let _ = windows::hide_all_notes(app);
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.is_exiting.store(true, Ordering::SeqCst);
                    state.flush_all_window_geometry();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let mut focused_any = false;
                for (label, win) in app.webview_windows() {
                    if label.starts_with("note-") {
                        let _ = win.unminimize();
                        let _ = win.show();
                        let _ = win.set_focus();
                        focused_any = true;
                    }
                }
                if !focused_any {
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        let _ = windows::show_all_notes(&handle);
                    });
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
