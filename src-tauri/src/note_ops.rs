//! Note changes shared by the app's commands and the MCP server.
//!
//! Each function only touches the database; the caller refreshes or closes the note's
//! window afterwards (the commands through the window module, the MCP server through the
//! running app, see `mcp::bridge`).

use uuid::Uuid;

use crate::db::{Database, NoteStateChange};
use crate::models::{
    canonicalize_tags, normalize_tags_for_locale, utc_now_iso, NoteRecord, NoteTab,
};
use crate::state::MAX_TABS_PER_NOTE;

fn load(db: &Database, note_id: &str) -> Result<NoteRecord, String> {
    db.get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())
}

// The changes below never rewrite a note's tabs: an open window may save typing at any
// moment, from this process or (for the MCP server) another one, and a whole-note write
// from an earlier read would put the old text back.

/// Archives a note (closing it) or brings it back from the archive.
pub fn set_archived(db: &Database, note_id: &str, archived: bool) -> Result<NoteRecord, String> {
    let change = NoteStateChange {
        is_archived: Some(archived),
        close_window: archived,
        ..Default::default()
    };
    db.update_note_state(note_id, &change, &utc_now_iso())?;
    load(db, note_id)
}

/// Moves a note to the trash (closing it); `restore_from_trash` brings it back.
pub fn move_to_trash(db: &Database, note_id: &str) -> Result<NoteRecord, String> {
    let now = utc_now_iso();
    let change = NoteStateChange {
        deleted_at: Some(Some(&now)),
        close_window: true,
        ..Default::default()
    };
    db.update_note_state(note_id, &change, &now)?;
    load(db, note_id)
}

/// Takes a note out of the trash (and out of the archive) into the active notes.
pub fn restore_from_trash(db: &Database, note_id: &str) -> Result<NoteRecord, String> {
    let change = NoteStateChange {
        is_archived: Some(false),
        deleted_at: Some(None),
        ..Default::default()
    };
    db.update_note_state(note_id, &change, &utc_now_iso())?;
    load(db, note_id)
}

/// Adds an empty tab at the end of a note; returns the note and the new tab's id.
/// `make_active` switches the note to it (what the + button in a note does).
pub fn add_tab(
    db: &Database,
    note_id: &str,
    title: Option<String>,
    make_active: bool,
) -> Result<(NoteRecord, String), String> {
    let before = load(db, note_id)?;
    let tab_id = Uuid::new_v4().to_string();
    let tab_title = title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Sayfa {}", before.tabs.len() + 1));
    let added = db.append_tab(
        note_id,
        &tab_id,
        &tab_title,
        MAX_TABS_PER_NOTE,
        make_active,
        &utc_now_iso(),
    )?;
    if !added {
        return Err(format!(
            "Bir notta en fazla {MAX_TABS_PER_NOTE} sekme olabilir"
        ));
    }
    Ok((load(db, note_id)?, tab_id))
}

/// Sets a note's color (one of the note themes).
pub fn set_color(db: &Database, note_id: &str, color: &str) -> Result<NoteRecord, String> {
    let change = NoteStateChange {
        color: Some(color),
        ..Default::default()
    };
    db.update_note_state(note_id, &change, &utc_now_iso())?;
    load(db, note_id)
}

/// Readies notes from a JSON backup for `Database::import_notes_safe`: gives notes without
/// an id one, matches their tags to the spellings already in use (a backup made under the
/// other UI locale must not split tags in two) and gives notes without tabs an empty one.
pub fn prepare_import(db: &Database, mut imported: Vec<NoteRecord>) -> Vec<NoteRecord> {
    let locale = db.get_app_locale();
    let mut known_tags = db.list_tags().unwrap_or_default();
    for note in &mut imported {
        if note.id.trim().is_empty() {
            note.id = Uuid::new_v4().to_string();
        }
        let normalized = normalize_tags_for_locale(std::mem::take(&mut note.tags), &locale);
        note.tags = canonicalize_tags(normalized, &known_tags);
        known_tags.extend(note.tags.iter().cloned());
        if note.tabs.is_empty() {
            let tab_id = Uuid::new_v4().to_string();
            let now = utc_now_iso();
            note.active_tab_id = tab_id.clone();
            note.tabs.push(NoteTab {
                id: tab_id,
                note_id: note.id.clone(),
                title: "Sayfa 1".to_string(),
                content: String::new(),
                plain_text: String::new(),
                position: 0,
                updated_at: now,
            });
        }
    }
    imported
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CreateNoteInput;
    use crate::state::AppState;

    fn temp_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("stash-ops-{}", Uuid::new_v4()));
        let db = Database::init(&dir.join("stash.db")).expect("init db");
        (
            AppState::new(db, dir.join("attachments"), dir.join("backups")),
            dir,
        )
    }

    #[test]
    fn archive_trash_and_restore_close_and_reopen_notes() {
        let (state, dir) = temp_state();
        let note = state.create_note(CreateNoteInput::default()).unwrap();
        assert!(note.window.is_open);

        let archived = set_archived(&state.db, &note.id, true).unwrap();
        assert!(archived.is_archived && !archived.window.is_open);
        let back = set_archived(&state.db, &note.id, false).unwrap();
        assert!(!back.is_archived);

        let trashed = move_to_trash(&state.db, &note.id).unwrap();
        assert!(trashed.deleted_at.is_some() && !trashed.window.is_open);
        let restored = restore_from_trash(&state.db, &note.id).unwrap();
        assert!(restored.deleted_at.is_none() && !restored.is_archived);

        assert!(set_archived(&state.db, "missing", true).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_tab_keeps_or_switches_the_active_tab_and_stops_at_the_limit() {
        let (state, dir) = temp_state();
        let note = state.create_note(CreateNoteInput::default()).unwrap();
        let first_tab = note.active_tab_id.clone();

        let (kept, tab_id) = add_tab(&state.db, &note.id, Some("Ideas".into()), false).unwrap();
        assert_eq!(kept.active_tab_id, first_tab);
        assert_eq!(kept.tabs[1].id, tab_id);
        assert_eq!(kept.tabs[1].title, "Ideas");
        let (switched, tab_id) = add_tab(&state.db, &note.id, None, true).unwrap();
        assert_eq!(switched.active_tab_id, tab_id);
        assert_eq!(switched.tabs[2].title, "Sayfa 3");

        while state.db.get_note(&note.id).unwrap().unwrap().tabs.len() < MAX_TABS_PER_NOTE {
            add_tab(&state.db, &note.id, None, false).unwrap();
        }
        assert!(add_tab(&state.db, &note.id, None, false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_changes_and_new_tabs_keep_text_saved_in_between() {
        let (state, dir) = temp_state();
        let note = state.create_note(CreateNoteInput::default()).unwrap();
        let tab = note.active_tab_id.clone();
        // A window saves typing after these functions could have read the note.
        state
            .db
            .update_tab_content(&note.id, &tab, None, "<p>typed</p>", "typed", &utc_now_iso())
            .unwrap();

        set_color(&state.db, &note.id, "rose").unwrap();
        add_tab(&state.db, &note.id, None, false).unwrap();
        set_archived(&state.db, &note.id, true).unwrap();
        let after = state.db.get_note(&note.id).unwrap().unwrap();
        assert_eq!(after.color, "rose");
        assert_eq!(after.tabs[0].content, "<p>typed</p>");
        assert_eq!(after.tabs.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_import_fills_ids_tabs_and_reuses_tag_spellings() {
        let (state, dir) = temp_state();
        state
            .create_note(CreateNoteInput {
                tags: Some(vec!["ıdeas".to_string()]),
                ..Default::default()
            })
            .unwrap();
        let mut incoming = state.db.get_note(&state.create_note(Default::default()).unwrap().id)
            .unwrap()
            .unwrap();
        incoming.id = String::new();
        incoming.tabs.clear();
        incoming.tags = vec!["IDEAS".to_string()];

        let prepared = prepare_import(&state.db, vec![incoming]);
        assert!(!prepared[0].id.is_empty());
        assert_eq!(prepared[0].tabs.len(), 1);
        assert_eq!(prepared[0].active_tab_id, prepared[0].tabs[0].id);
        assert_eq!(prepared[0].tags, vec!["ıdeas".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
