use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::models::utc_now_iso;
use crate::state::AppState;
use crate::windows;

pub fn start_reminder_loop(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));

        let state = app.state::<AppState>();
        if state.is_exiting.load(Ordering::Relaxed) {
            break;
        }

        let now_iso = utc_now_iso();
        let due = match state.db.due_reminders(&now_iso) {
            Ok(items) => items,
            Err(_) => continue,
        };

        for (note_id, title) in due {
            let _ = state.db.mark_reminder_notified(&note_id);

            let display_title = if title.trim().is_empty() {
                "Stash Hatırlatıcı".to_string()
            } else {
                format!("Hatırlatıcı: {}", title.trim())
            };

            let _ = app
                .notification()
                .builder()
                .title(&display_title)
                .body("Yapışkan notunun hatırlatma zamanı geldi.")
                .show();

            if let Ok(Some(mut note)) = state.db.get_note(&note_id) {
                note.window.is_open = true;
                let _ = state.db.set_window_open(&note_id, true);
                let _ = windows::open_note_window(&app, &note);
                windows::emit_note_updated(&app, &note);
            }
        }
    });
}
