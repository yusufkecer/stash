//! The note as it is kept in the sync repo: only what a note *is* (its text, tabs, tags,
//! colors, trash and archive state, reminder), never how one computer shows it (window
//! place and size, edge, pinned, opened...). Written as JSON with a fixed field order, so
//! the same note always gives the same bytes and "changed since the last sync" is a plain
//! comparison with the copy kept from that sync.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::clipboard::encode_uri_component_simple;
use crate::markdown::plain_text_from_html;
use crate::models::{NoteRecord, NoteTab, NoteWindowState};

/// How image sources pointing into the attachments folder are written in the repo:
/// the same on every computer, wherever that computer keeps its attachments.
pub const SYNC_SRC_PREFIX: &str = "stash-sync://attachments/";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncTab {
    pub id: String,
    pub title: String,
    pub content: String,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncNote {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub title_color: Option<String>,
    pub color: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub deleted_at: Option<String>,
    #[serde(default)]
    pub reminder_at: Option<String>,
    #[serde(default)]
    pub is_locked: bool,
    #[serde(default)]
    pub is_obscured: bool,
    pub created_at: String,
    pub updated_at: String,
    pub tabs: Vec<SyncTab>,
}

impl SyncNote {
    /// The repo form of a local note. Tabs are listed in their order, and images in this
    /// computer's attachments folder are written in the shared `stash-sync://` form.
    pub fn from_record(note: &NoteRecord, attachments_dir: &Path) -> SyncNote {
        let mut tabs: Vec<&NoteTab> = note.tabs.iter().collect();
        // Two tabs at the same place (an old import) are still always listed alike, or
        // the note would look changed between two reads
        tabs.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| a.id.cmp(&b.id)));
        SyncNote {
            id: note.id.clone(),
            title: note.title.clone(),
            title_color: note.title_color.clone(),
            color: note.color.clone(),
            tags: note.tags.clone(),
            is_archived: note.is_archived,
            deleted_at: note.deleted_at.clone(),
            reminder_at: note.reminder_at.clone(),
            is_locked: note.window.is_locked,
            is_obscured: note.window.is_obscured,
            created_at: note.created_at.clone(),
            updated_at: note.updated_at.clone(),
            tabs: tabs
                .into_iter()
                .map(|tab| SyncTab {
                    id: tab.id.clone(),
                    title: tab.title.clone(),
                    content: to_sync_sources(&tab.content, attachments_dir),
                    position: tab.position,
                })
                .collect(),
        }
    }

    /// The bytes kept in the repo: pretty JSON in a fixed field order, ending in a newline.
    pub fn to_canonical_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    pub fn from_json(text: &str) -> Result<SyncNote, String> {
        let note: SyncNote =
            serde_json::from_str(text).map_err(|e| format!("Unreadable synced note: {e}"))?;
        if note.id.trim().is_empty() || !is_safe_id(&note.id) {
            return Err("Synced note has no usable id".to_string());
        }
        // Tab ids are keys here too: one missing or used twice cannot be stored. (Never part
        // of a path, so any other id an older import brought in is kept as it is.)
        let mut seen = std::collections::HashSet::new();
        if note
            .tabs
            .iter()
            .any(|tab| tab.id.trim().is_empty() || tab.id.len() > 128 || !seen.insert(tab.id.as_str()))
        {
            return Err(format!("Synced note {} has an unusable tab id", note.id));
        }
        Ok(note)
    }

    /// The attachment files this note's images use (file names, repo-safe only).
    pub fn attachment_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for tab in &self.tabs {
            for name in sync_attachment_names(&tab.content) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// This note as a local record. `existing` is the note as this computer has it, if it
    /// has it: its window, the tab it shows and whether its reminder already went off are
    /// this computer's own and are kept. A note new here arrives closed, and a reminder whose
    /// time had passed by `now` arrives as gone off (see `reminder_already_due`).
    pub fn to_record(
        &self,
        existing: Option<&NoteRecord>,
        attachments_dir: &Path,
        now: &str,
    ) -> NoteRecord {
        let mut window = existing
            .map(|note| note.window.clone())
            .unwrap_or_else(|| default_window(false));
        window.is_locked = self.is_locked;
        window.is_obscured = self.is_obscured;
        // A note that went to the trash or the archive elsewhere is closed here too
        if self.deleted_at.is_some() || self.is_archived {
            window.is_open = false;
        }

        let tabs: Vec<NoteTab> = self
            .tabs
            .iter()
            .map(|tab| {
                let content = from_sync_sources(&tab.content, attachments_dir);
                let kept = existing
                    .and_then(|note| note.tabs.iter().find(|old| old.id == tab.id))
                    .filter(|old| old.title == tab.title && old.content == content);
                NoteTab {
                    id: tab.id.clone(),
                    note_id: self.id.clone(),
                    title: tab.title.clone(),
                    plain_text: plain_text_from_html(&content),
                    content,
                    position: tab.position,
                    updated_at: kept
                        .map(|old| old.updated_at.clone())
                        .unwrap_or_else(|| self.updated_at.clone()),
                }
            })
            .collect();

        let active_tab_id = existing
            .map(|note| note.active_tab_id.clone())
            .filter(|id| tabs.iter().any(|tab| &tab.id == id))
            .or_else(|| tabs.first().map(|tab| tab.id.clone()))
            .unwrap_or_default();
        // The same reminder this computer already has: whether it went off here is kept.
        // Otherwise (a note new here, a conflict copy, a reminder moved elsewhere) one whose
        // time has already passed counts as gone off: it was due while this computer did
        // not have it, so it is not played now (a computer syncing for the first time would
        // otherwise play every past reminder at once)
        let reminder_notified = existing
            .filter(|note| note.reminder_at == self.reminder_at)
            .map(|note| note.reminder_notified)
            .unwrap_or_else(|| reminder_already_due(self.reminder_at.as_deref(), now));

        NoteRecord {
            id: self.id.clone(),
            title: self.title.clone(),
            title_color: self.title_color.clone(),
            color: self.color.clone(),
            tags: self.tags.clone(),
            is_archived: self.is_archived,
            deleted_at: self.deleted_at.clone(),
            reminder_at: self.reminder_at.clone(),
            reminder_notified,
            active_tab_id,
            tabs,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            window,
        }
    }
}

/// Whether a reminder's time is at or before `now` (both RFC 3339). Times that do not read
/// as dates are compared as text, the way the reminder loop compares them.
fn reminder_already_due(reminder_at: Option<&str>, now: &str) -> bool {
    let Some(at) = reminder_at else {
        return false;
    };
    match (
        chrono::DateTime::parse_from_rfc3339(at),
        chrono::DateTime::parse_from_rfc3339(now),
    ) {
        (Ok(at), Ok(now)) => at <= now,
        _ => at <= now,
    }
}

/// The window a note gets on a computer that never showed it before.
pub fn default_window(is_open: bool) -> NoteWindowState {
    NoteWindowState {
        x: 110.0,
        y: 96.0,
        width: 360.0,
        height: 400.0,
        is_pinned: false,
        is_open,
        is_collapsed: false,
        is_locked: false,
        keep_open: false,
        is_obscured: false,
        dock_side: None,
        opacity: 0.94,
        font_scale: 1.0,
        pre_collapse_height: None,
        pre_dock_bounds: None,
    }
}

/// Note ids, tab ids and attachment names come from the repo and end up in paths and
/// file names: only plain characters are accepted.
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id != "."
        && id != ".."
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// Calls `rewrite` on every `src="..."` value in `html`; a returned value replaces it.
fn rewrite_sources(html: &str, rewrite: impl Fn(&str) -> Option<String>) -> String {
    const MARK: &str = "src=\"";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find(MARK) {
        let value_start = start + MARK.len();
        out.push_str(&rest[..value_start]);
        let after = &rest[value_start..];
        let Some(end) = after.find('"') else {
            out.push_str(after);
            return out;
        };
        let value = &after[..end];
        match rewrite(value) {
            Some(new_value) => out.push_str(&new_value),
            None => out.push_str(value),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            // Both are ASCII hex digits, so this slice sits on character boundaries
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// The local file an image source points at, for the forms the app writes: its own
/// `stash-local://` and the WebView's asset URLs.
fn local_path_of_source(src: &str) -> Option<String> {
    let lower = src.to_ascii_lowercase();
    let encoded = ["stash-local://", "http://asset.localhost/", "https://asset.localhost/", "asset://localhost/"]
        .iter()
        .find(|prefix| lower.starts_with(*prefix))
        .map(|prefix| &src[prefix.len()..])?;
    let encoded = encoded.split(['?', '#']).next().unwrap_or(encoded);
    Some(percent_decode(encoded))
}

/// Folder paths compared the way Windows does: case and slash direction aside.
fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Local image sources in the attachments folder, written the repo's way.
pub fn to_sync_sources(html: &str, attachments_dir: &Path) -> String {
    if !html.contains("src=\"") {
        return html.to_string();
    }
    rewrite_sources(html, |src| {
        let path = local_path_of_source(src)?;
        let path = Path::new(&path);
        let name = path.file_name()?.to_str()?;
        if !is_safe_id(name) || !same_folder(path.parent()?, attachments_dir) {
            return None;
        }
        Some(format!("{SYNC_SRC_PREFIX}{name}"))
    })
}

/// The repo's image sources pointed at this computer's attachments folder.
pub fn from_sync_sources(html: &str, attachments_dir: &Path) -> String {
    if !html.contains(SYNC_SRC_PREFIX) {
        return html.to_string();
    }
    rewrite_sources(html, |src| {
        let name = src.strip_prefix(SYNC_SRC_PREFIX)?;
        if !is_safe_id(name) {
            return None;
        }
        let path = attachments_dir.join(name);
        Some(format!(
            "stash-local://{}",
            encode_uri_component_simple(&path.to_string_lossy())
        ))
    })
}

/// File names of the attachments the repo form of `html` refers to.
pub fn sync_attachment_names(html: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find(SYNC_SRC_PREFIX) {
        let after = &rest[start + SYNC_SRC_PREFIX.len()..];
        let end = after.find(['"', '\'', ' ', ')', '<']).unwrap_or(after.len());
        let name = &after[..end];
        if is_safe_id(name) && !names.iter().any(|n: &String| n == name) {
            names.push(name.to_string());
        }
        rest = &after[end..];
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Before `record()`'s reminder (2026-12-11 09:00).
    const NOW: &str = "2026-12-10T10:00:00.000Z";

    fn dir() -> PathBuf {
        PathBuf::from("C:\\Users\\me\\AppData\\Roaming\\Stash\\attachments")
    }

    fn record() -> NoteRecord {
        let shot = encode_uri_component_simple("C:\\Users\\me\\AppData\\Roaming\\Stash\\attachments\\a1b2.png");
        NoteRecord {
            id: "n1".to_string(),
            title: "Yemek".to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec!["ev".to_string(), "liste".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: Some("2026-12-11T09:00:00.000Z".to_string()),
            reminder_notified: true,
            active_tab_id: "t2".to_string(),
            tabs: vec![
                NoteTab {
                    id: "t2".to_string(),
                    note_id: "n1".to_string(),
                    title: "İkinci".to_string(),
                    content: format!("<p><img src=\"http://asset.localhost/{shot}\"></p>"),
                    plain_text: String::new(),
                    position: 1,
                    updated_at: "2026-12-10T10:00:00.000Z".to_string(),
                },
                NoteTab {
                    id: "t1".to_string(),
                    note_id: "n1".to_string(),
                    title: "Sayfa 1".to_string(),
                    content: "<p>Süt</p>".to_string(),
                    plain_text: "Süt".to_string(),
                    position: 0,
                    updated_at: "2026-12-10T10:00:00.000Z".to_string(),
                },
            ],
            created_at: "2026-12-01T10:00:00.000Z".to_string(),
            updated_at: "2026-12-10T10:00:00.000Z".to_string(),
            window: NoteWindowState {
                x: 640.0,
                y: 0.0,
                is_locked: true,
                dock_side: Some(crate::models::DockSide::Top),
                ..default_window(true)
            },
        }
    }

    #[test]
    fn keeps_what_a_note_is_and_leaves_out_how_this_computer_shows_it() {
        let note = record();
        let synced = SyncNote::from_record(&note, &dir());
        assert_eq!(synced.tabs[0].id, "t1");
        assert_eq!(synced.tabs[1].id, "t2");
        assert!(synced.is_locked);
        assert_eq!(synced.tabs[1].content, "<p><img src=\"stash-sync://attachments/a1b2.png\"></p>");

        // Moving or docking the window, or switching tabs, is not a change to sync
        let mut moved = note.clone();
        moved.window.x = 10.0;
        moved.window.dock_side = None;
        moved.window.is_open = false;
        moved.active_tab_id = "t1".to_string();
        moved.reminder_notified = false;
        assert_eq!(
            SyncNote::from_record(&moved, &dir()).to_canonical_json(),
            synced.to_canonical_json()
        );

        // The same note always gives the same bytes, and reads back as it was
        let json = synced.to_canonical_json();
        assert!(json.ends_with('\n'));
        assert_eq!(SyncNote::from_json(&json).unwrap(), synced);
    }

    #[test]
    fn images_point_at_each_computers_own_attachments_folder() {
        let synced = SyncNote::from_record(&record(), &dir());
        assert_eq!(synced.attachment_names(), vec!["a1b2.png".to_string()]);

        let other = PathBuf::from("D:\\Data\\Stash\\attachments");
        let local = synced.to_record(None, &other, NOW);
        let tab = local.tabs.iter().find(|tab| tab.id == "t2").unwrap();
        assert_eq!(
            tab.content,
            format!(
                "<p><img src=\"stash-local://{}\"></p>",
                encode_uri_component_simple("D:\\Data\\Stash\\attachments\\a1b2.png")
            )
        );
        // ...and that form goes back to the same repo form
        assert_eq!(to_sync_sources(&tab.content, &other), synced.tabs[1].content);
    }

    #[test]
    fn images_from_anywhere_else_are_left_alone() {
        let html = "<img src=\"https://example.com/a.png\"><img src=\"stash-local://C%3A%5CPics%5Cb.png\">";
        assert_eq!(to_sync_sources(html, &dir()), html);
        // A repo name that would reach outside the attachments folder is not used
        let sneaky = "<img src=\"stash-sync://attachments/..%5C..%5Cx.png\">";
        assert_eq!(from_sync_sources(sneaky, &dir()), sneaky);
        assert!(sync_attachment_names(sneaky).is_empty());
    }

    #[test]
    fn a_reminder_that_was_due_before_it_arrived_does_not_go_off_here() {
        let synced = SyncNote::from_record(&record(), &dir());
        let later = "2026-12-11T12:00:00.000Z";

        // New here, its time already past (a computer's first sync, or a conflict copy)
        assert!(synced.to_record(None, &dir(), later).reminder_notified);
        // Due exactly now counts as past; another offset is compared as the same instant
        assert!(synced.to_record(None, &dir(), "2026-12-11T09:00:00.000Z").reminder_notified);
        assert!(synced.to_record(None, &dir(), "2026-12-11T11:00:00.000+02:00").reminder_notified);
        // Still to come: it goes off here when its time comes
        assert!(!synced.to_record(None, &dir(), NOW).reminder_notified);
        // No reminder at all
        let mut none = synced.clone();
        none.reminder_at = None;
        assert!(!none.to_record(None, &dir(), later).reminder_notified);

        // Moved elsewhere to a time that has passed since: not played here either
        let mut existing = record();
        existing.reminder_at = Some("2026-12-12T09:00:00.000Z".to_string());
        existing.reminder_notified = false;
        assert!(synced.to_record(Some(&existing), &dir(), later).reminder_notified);
        // Moved to a time still to come: goes off here
        let mut moved = synced.clone();
        moved.reminder_at = Some("2026-12-13T09:00:00.000Z".to_string());
        assert!(!moved.to_record(Some(&existing), &dir(), later).reminder_notified);
        // The same reminder this computer has not played yet stays unplayed (its own loop
        // plays it), even though its time has passed
        let mut pending = record();
        pending.reminder_notified = false;
        assert!(!synced.to_record(Some(&pending), &dir(), later).reminder_notified);
    }

    #[test]
    fn a_note_new_here_arrives_closed_and_an_existing_one_keeps_its_window() {
        let synced = SyncNote::from_record(&record(), &dir());
        let fresh = synced.to_record(None, &dir(), NOW);
        assert!(!fresh.window.is_open);
        assert!(fresh.window.is_locked);
        assert!(!fresh.reminder_notified);
        assert_eq!(fresh.active_tab_id, "t1");

        let existing = record();
        let kept = synced.to_record(Some(&existing), &dir(), NOW);
        assert_eq!(kept.window.x, 640.0);
        assert_eq!(kept.window.dock_side, existing.window.dock_side);
        assert_eq!(kept.active_tab_id, "t2");
        // Same reminder: it already went off here
        assert!(kept.reminder_notified);

        let mut trashed = synced.clone();
        trashed.deleted_at = Some("2026-12-10T11:00:00.000Z".to_string());
        assert!(!trashed.to_record(Some(&existing), &dir(), NOW).window.is_open);
    }

    #[test]
    fn tabs_at_the_same_place_are_always_listed_alike() {
        let mut a = record();
        for tab in &mut a.tabs {
            tab.position = 0;
        }
        let mut b = a.clone();
        b.tabs.reverse();
        assert_eq!(
            SyncNote::from_record(&a, &dir()).to_canonical_json(),
            SyncNote::from_record(&b, &dir()).to_canonical_json()
        );
    }

    #[test]
    fn unusable_ids_are_refused() {
        assert!(is_safe_id("3f2a-01_b.png"));
        assert!(!is_safe_id(""));
        assert!(!is_safe_id(".."));
        assert!(!is_safe_id("a/b"));
        assert!(!is_safe_id("a\\b"));
        assert!(SyncNote::from_json("{\"id\":\"../x\"}").is_err());

        let mut twice = SyncNote::from_record(&record(), &dir());
        twice.tabs[1].id = twice.tabs[0].id.clone();
        assert!(SyncNote::from_json(&twice.to_canonical_json()).is_err());
        let mut blank = SyncNote::from_record(&record(), &dir());
        blank.tabs[0].id = " ".to_string();
        assert!(SyncNote::from_json(&blank.to_canonical_json()).is_err());
        let fine = SyncNote::from_record(&record(), &dir());
        assert_eq!(SyncNote::from_json(&fine.to_canonical_json()).unwrap(), fine);
    }
}
