use tauri::App;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::clipboard;
use crate::windows;

pub fn setup_shortcuts(app: &App) {
    // A global shortcut is taken from every other program while Stash runs. Alt+Shift+N
    // (like Alt+Shift+V below) is left alone by common programs, where Ctrl+Shift+N was
    // their new private window (browsers), new folder (Explorer) or new window (VS Code).
    let new_note_shortcut = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyN);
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
        eprintln!("Failed to register global shortcut (Alt+Shift+N): {err}");
    }

    // Alt+Shift+V: no Ctrl+Alt in the chord, because Windows reports AltGr as Ctrl+Alt and any
    // Ctrl+Alt(+Shift) combination would swallow AltGr characters on some layouts. It also
    // leaves Ctrl+Shift+V (paste as plain text) alone.
    let clipboard_shortcut = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyV);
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
        eprintln!("Failed to register global shortcut (Alt+Shift+V): {err}");
    }
}
