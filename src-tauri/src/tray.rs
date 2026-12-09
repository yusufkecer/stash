use tauri::{
    menu::{Menu, MenuBuilder, MenuItem},
    tray::TrayIconBuilder,
    App, AppHandle, Manager, Runtime,
};
#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};

use crate::clipboard;
use crate::state::AppState;
use crate::windows;

const TRAY_ID: &str = "stash-tray";

fn tray_labels(locale: &str) -> (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str) {
    #[cfg(target_os = "macos")]
    {
        if locale == "en" {
            (
                "Stash — Sticky Notes",
                "New Note (⌃⌥N)",
                "Note from Clipboard (⌃⌥V)",
                "Notes Manager (Hub)",
                "Show Hidden Notes",
                "Hide All Notes",
                "Quit",
            )
        } else {
            (
                "Stash — Yapışkan Notlar",
                "Yeni Not (⌃⌥N)",
                "Panodan Not Oluştur (⌃⌥V)",
                "Not Yöneticisi (Hub)",
                "Gizlenen Notları Göster",
                "Tüm Notları Gizle",
                "Çıkış",
            )
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if locale == "en" {
            (
                "Stash — Sticky Notes",
                "New Note (Ctrl+Shift+N)",
                "Note from Clipboard (Alt+Shift+V)",
                "Notes Manager (Hub)",
                "Show Hidden Notes",
                "Hide All Notes",
                "Quit",
            )
        } else {
            (
                "Stash — Yapışkan Notlar",
                "Yeni Not (Ctrl+Shift+N)",
                "Panodan Not Oluştur (Alt+Shift+V)",
                "Not Yöneticisi (Hub)",
                "Gizlenen Notları Göster",
                "Tüm Notları Gizle",
                "Çıkış",
            )
        }
    }
}

fn build_tray_menu<R: Runtime, M: Manager<R>>(manager: &M, locale: &str) -> tauri::Result<Menu<R>> {
    let (_tip, new_lbl, clip_lbl, hub_lbl, show_lbl, hide_lbl, quit_lbl) = tray_labels(locale);

    let new_note = MenuItem::with_id(manager, "new_note", new_lbl, true, None::<&str>)?;
    let clip_note = MenuItem::with_id(manager, "clip_note", clip_lbl, true, None::<&str>)?;
    let open_hub = MenuItem::with_id(manager, "open_hub", hub_lbl, true, None::<&str>)?;
    let show_all = MenuItem::with_id(manager, "show_all", show_lbl, true, None::<&str>)?;
    let hide_all = MenuItem::with_id(manager, "hide_all", hide_lbl, true, None::<&str>)?;
    let quit = MenuItem::with_id(manager, "quit", quit_lbl, true, None::<&str>)?;

    MenuBuilder::new(manager)
        .item(&new_note)
        .item(&clip_note)
        .item(&open_hub)
        .separator()
        .item(&show_all)
        .item(&hide_all)
        .separator()
        .item(&quit)
        .build()
}

pub fn update_tray_locale(app: &AppHandle, locale: &str) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let (tooltip, ..) = tray_labels(locale);
    let _ = tray.set_tooltip(Some(tooltip));
    if let Ok(menu) = build_tray_menu(app, locale) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let locale = app
        .try_state::<AppState>()
        .map(|s| s.db.get_app_locale())
        .unwrap_or_else(|| "tr".to_string());
    let (tooltip, ..) = tray_labels(&locale);
    let menu = build_tray_menu(app, &locale)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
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
                crate::quit_app(app);
            }
            _ => {}
        });

    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Left click opens only the Hub; notes are shown via "Show Hidden Notes" in the menu.
                let handle = tray.app_handle().clone();
                std::thread::spawn(move || {
                    let _ = windows::open_hub_window(&handle);
                });
            }
        });
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(icon) =
            tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))
        {
            #[allow(deprecated)]
            {
                builder = builder.icon(icon).icon_as_template(true);
            }
        } else if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
    }

    builder.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_tray_template_icon_decodes_cleanly() {
        let icon =
            tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))
                .expect("tray-template.png should decode as a valid PNG");
        assert!(icon.width() > 0 && icon.height() > 0);
    }
}
