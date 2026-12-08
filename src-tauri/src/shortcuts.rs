use tauri::App;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::clipboard;
use crate::windows;

pub fn setup_shortcuts(app: &App) {
    let new_note_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyN);
    if let Err(err) = app
        .global_shortcut()
        .on_shortcut(new_note_shortcut, |app_handle, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    let _ = windows::create_and_open_note(&handle);
                });
            }
        })
    {
        eprintln!("Global kısayol (Ctrl+Shift+N) kaydedilemedi: {err}");
    }

    // Use Ctrl+Alt+V so we never hijack OS-wide Ctrl+Shift+V ("Paste as plain text")
    let clipboard_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyV);
    if let Err(err) = app
        .global_shortcut()
        .on_shortcut(clipboard_shortcut, |app_handle, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    let _ = clipboard::capture_clipboard_to_note(&handle);
                });
            }
        })
    {
        eprintln!("Global kısayol (Ctrl+Alt+V) kaydedilemedi: {err}");
    }
}
