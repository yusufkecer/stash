use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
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

            let is_en = state.db.get_app_locale() == "en";
            let display_title = match (title.trim().is_empty(), is_en) {
                (true, true) => "Stash Reminder".to_string(),
                (true, false) => "Stash Hatırlatıcı".to_string(),
                (false, true) => format!("Reminder: {}", title.trim()),
                (false, false) => format!("Hatırlatıcı: {}", title.trim()),
            };
            let body = if is_en {
                "It's time for your sticky note reminder."
            } else {
                "Yapışkan notunun hatırlatma zamanı geldi."
            };

            let _ = app
                .notification()
                .builder()
                .title(&display_title)
                .body(body)
                .show();

            if let Ok(Some(mut note)) = state.db.get_note(&note_id) {
                note.window.is_open = true;
                let _ = state.db.set_window_open(&note_id, true);
                let _ = windows::open_note_window(&app, &note);
                windows::emit_note_updated(&app, &note);
            }
            // Ask the note to expand (or open out of its edge tab), come to the front and
            // flash. A window created just now may miss this; it checks on load instead.
            let _ = app.emit_to(
                windows::note_window_label(&note_id),
                "note:reminder-due",
                (),
            );
        }
    });
}
