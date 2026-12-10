use tauri::App;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::clipboard;
use crate::windows;

pub fn setup_shortcuts(app: &App) {
    #[cfg(target_os = "macos")]
    let (new_note_shortcut, new_note_label) = (
        // Ctrl+Option+N avoids macOS global Cmd+Shift+N conflicts (Finder New Folder,
        // Chrome/Safari New Incognito/Private Window).
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyN),
        "Ctrl+Option+N",
    );
    #[cfg(not(target_os = "macos"))]
    let (new_note_shortcut, new_note_label) = (
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyN),
        "Ctrl+Shift+N",
    );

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
        eprintln!("Failed to register global shortcut ({new_note_label}): {err}");
    }

    // On macOS, Ctrl+Option+V avoids US-layout Option+Shift+V (which types `◊`).
    // On Windows/Linux, Alt+Shift+V avoids Ctrl+Alt because Windows reports AltGr as Ctrl+Alt
    // and any Ctrl+Alt(+Shift) combination would swallow AltGr characters on some layouts. It
    // also leaves Ctrl+Shift+V (paste as plain text) alone.
    #[cfg(target_os = "macos")]
    let (clipboard_shortcut, clipboard_label) = (
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyV),
        "Ctrl+Option+V",
    );
    #[cfg(not(target_os = "macos"))]
    let (clipboard_shortcut, clipboard_label) = (
        Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyV),
        "Alt+Shift+V",
    );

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
        eprintln!("Failed to register global shortcut ({clipboard_label}): {err}");
    }
}
