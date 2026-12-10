//! Three-way merge of one note changed both on this computer and in the repo since the
//! last sync. `base` is the note as it was at that sync (none when the two never synced).
//!
//! - A field only one side changed takes that side's value; both sides making the same
//!   change is no conflict. Both changing a setting (title, color, trash, reminder...)
//!   differently: the more recently edited side wins.
//! - Tags merge as sets: additions and removals from both sides.
//! - Tabs are matched by id; a tab added or removed on one side is added or removed.
//! - Both sides changing the *text* of the same tab differently is a conflict: this
//!   computer's text stays in the note, and the repo's version is kept as a separate
//!   "(çakışma)" note, so no writing is ever lost.

use super::model::{SyncNote, SyncTab};
use crate::models::normalize_iso;

/// Tag given to the copy holding the other side's text after a conflict.
pub const CONFLICT_TAG: &str = "çakışma";

#[derive(Debug, Clone)]
pub struct Merged {
    pub note: SyncNote,
    /// The repo's version of a note whose text both sides changed, as a new note.
    pub conflict_copy: Option<SyncNote>,
}

/// One value out of three: the side that changed it, or the newer side if both did.
fn pick<T: Clone + PartialEq>(base: Option<&T>, local: &T, remote: &T, remote_newer: bool) -> T {
    if local == remote {
        return local.clone();
    }
    if let Some(base) = base {
        if base == local {
            return remote.clone();
        }
        if base == remote {
            return local.clone();
        }
    }
    if remote_newer {
        remote.clone()
    } else {
        local.clone()
    }
}

/// Whether both sides changed a text value differently (with no base, any difference).
fn text_conflict(base: Option<&String>, local: &String, remote: &String) -> bool {
    if local == remote {
        return false;
    }
    match base {
        Some(base) => base != local && base != remote,
        None => true,
    }
}

fn merge_tags(base: Option<&[String]>, local: &[String], remote: &[String]) -> Vec<String> {
    let base: &[String] = base.unwrap_or(&[]);
    let mut out: Vec<String> = Vec::new();
    for tag in local {
        let removed_remotely = base.contains(tag) && !remote.contains(tag);
        if !removed_remotely && !out.contains(tag) {
            out.push(tag.clone());
        }
    }
    for tag in remote {
        let removed_locally = base.contains(tag) && !local.contains(tag);
        if !removed_locally && !out.contains(tag) {
            out.push(tag.clone());
        }
    }
    out
}

fn same_text(a: &SyncTab, b: &SyncTab) -> bool {
    a.title == b.title && a.content == b.content
}

/// Merges the tabs; the flag says both sides changed the text of a tab differently.
fn merge_tabs(
    base: Option<&[SyncTab]>,
    local: &[SyncTab],
    remote: &[SyncTab],
    remote_newer: bool,
) -> (Vec<SyncTab>, bool) {
    let base_tabs: &[SyncTab] = base.unwrap_or(&[]);
    let find = |tabs: &[SyncTab], id: &str| tabs.iter().find(|tab| tab.id == id).cloned();

    let mut ids: Vec<String> = Vec::new();
    for tab in local.iter().chain(remote.iter()).chain(base_tabs.iter()) {
        if !ids.contains(&tab.id) {
            ids.push(tab.id.clone());
        }
    }

    let mut conflict = false;
    let mut kept: Vec<(SyncTab, usize)> = Vec::new();
    for (order, id) in ids.iter().enumerate() {
        let b = find(base_tabs, id.as_str());
        let l = find(local, id.as_str());
        let r = find(remote, id.as_str());
        let tab = match (l, r) {
            (Some(l), Some(r)) => {
                let title_conflict = text_conflict(b.as_ref().map(|b| &b.title), &l.title, &r.title);
                let content_conflict =
                    text_conflict(b.as_ref().map(|b| &b.content), &l.content, &r.content);
                if title_conflict || content_conflict {
                    conflict = true;
                }
                Some(SyncTab {
                    id: id.clone(),
                    title: if title_conflict {
                        l.title.clone()
                    } else {
                        pick(b.as_ref().map(|b| &b.title), &l.title, &r.title, remote_newer)
                    },
                    content: if content_conflict {
                        l.content.clone()
                    } else {
                        pick(b.as_ref().map(|b| &b.content), &l.content, &r.content, remote_newer)
                    },
                    position: pick(
                        b.as_ref().map(|b| &b.position),
                        &l.position,
                        &r.position,
                        remote_newer,
                    ),
                })
            }
            // Removed in the repo: gone here too, unless its text changed here since
            (Some(l), None) => match &b {
                Some(b) if same_text(b, &l) => None,
                _ => Some(l),
            },
            // Removed here: gone, unless its text changed in the repo since
            (None, Some(r)) => match &b {
                Some(b) if same_text(b, &r) => None,
                _ => Some(r),
            },
            (None, None) => None,
        };
        if let Some(tab) = tab {
            kept.push((tab, order));
        }
    }

    kept.sort_by(|a, b| a.0.position.cmp(&b.0.position).then(a.1.cmp(&b.1)));
    let tabs = kept
        .into_iter()
        .enumerate()
        .map(|(index, (mut tab, _))| {
            tab.position = index as i32;
            tab
        })
        .collect();
    (tabs, conflict)
}

/// Merges a note both sides changed. `new_id` gives fresh ids for a conflict copy (its
/// tabs need their own ids too); `now` is its creation time.
pub fn merge_note(
    base: Option<&SyncNote>,
    local: &SyncNote,
    remote: &SyncNote,
    new_id: &mut dyn FnMut() -> String,
    now: &str,
) -> Merged {
    let local_time = normalize_iso(&local.updated_at);
    let remote_time = normalize_iso(&remote.updated_at);
    let remote_newer = remote_time > local_time;

    let (mut tabs, conflict) = merge_tabs(
        base.map(|b| b.tabs.as_slice()),
        &local.tabs,
        &remote.tabs,
        remote_newer,
    );
    if tabs.is_empty() {
        // A note always has a tab: both sides emptied it differently, keep this side's
        tabs = if local.tabs.is_empty() { remote.tabs.clone() } else { local.tabs.clone() };
    }

    let created_local = normalize_iso(&local.created_at);
    let created_remote = normalize_iso(&remote.created_at);
    let note = SyncNote {
        id: local.id.clone(),
        title: pick(base.map(|b| &b.title), &local.title, &remote.title, remote_newer),
        title_color: pick(
            base.map(|b| &b.title_color),
            &local.title_color,
            &remote.title_color,
            remote_newer,
        ),
        color: pick(base.map(|b| &b.color), &local.color, &remote.color, remote_newer),
        tags: merge_tags(base.map(|b| b.tags.as_slice()), &local.tags, &remote.tags),
        is_archived: pick(
            base.map(|b| &b.is_archived),
            &local.is_archived,
            &remote.is_archived,
            remote_newer,
        ),
        deleted_at: pick(
            base.map(|b| &b.deleted_at),
            &local.deleted_at,
            &remote.deleted_at,
            remote_newer,
        ),
        reminder_at: pick(
            base.map(|b| &b.reminder_at),
            &local.reminder_at,
            &remote.reminder_at,
            remote_newer,
        ),
        is_locked: pick(
            base.map(|b| &b.is_locked),
            &local.is_locked,
            &remote.is_locked,
            remote_newer,
        ),
        is_obscured: pick(
            base.map(|b| &b.is_obscured),
            &local.is_obscured,
            &remote.is_obscured,
            remote_newer,
        ),
        created_at: if created_remote < created_local {
            remote.created_at.clone()
        } else {
            local.created_at.clone()
        },
        updated_at: if remote_newer {
            remote.updated_at.clone()
        } else {
            local.updated_at.clone()
        },
        tabs,
    };

    let conflict_copy = if conflict {
        let mut copy = remote.clone();
        copy.id = new_id();
        let title = remote.title.trim();
        copy.title = if title.is_empty() {
            format!("({CONFLICT_TAG})")
        } else {
            format!("{title} ({CONFLICT_TAG})")
        };
        if !copy.tags.iter().any(|tag| tag == CONFLICT_TAG) {
            copy.tags.push(CONFLICT_TAG.to_string());
        }
        copy.deleted_at = None;
        copy.is_archived = false;
        // The merged note keeps the reminder: the copy holds only the other text, or the
        // same reminder would go off twice
        copy.reminder_at = None;
        copy.created_at = now.to_string();
        copy.updated_at = now.to_string();
        for tab in &mut copy.tabs {
            tab.id = new_id();
        }
        Some(copy)
    } else {
        None
    };

    Merged { note, conflict_copy }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, content: &str, position: i32) -> SyncTab {
        SyncTab {
            id: id.to_string(),
            title: format!("Sayfa {}", position + 1),
            content: content.to_string(),
            position,
        }
    }

    fn note(updated_at: &str) -> SyncNote {
        SyncNote {
            id: "n1".to_string(),
            title: "Yemek".to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec!["ev".to_string(), "liste".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            is_locked: false,
            is_obscured: false,
            created_at: "2026-12-01T10:00:00.000Z".to_string(),
            updated_at: updated_at.to_string(),
            tabs: vec![tab("t1", "<p>Süt</p>", 0), tab("t2", "<p>Ekmek</p>", 1)],
        }
    }

    const BASE: &str = "2026-12-10T10:00:00.000Z";
    const EARLIER: &str = "2026-12-10T11:00:00.000Z";
    const LATER: &str = "2026-12-10T12:00:00.000Z";

    fn ids() -> impl FnMut() -> String {
        let mut next = 0;
        move || {
            next += 1;
            format!("new-{next}")
        }
    }

    fn merge(base: Option<&SyncNote>, local: &SyncNote, remote: &SyncNote) -> Merged {
        let mut new_id = ids();
        merge_note(base, local, remote, &mut new_id, "2026-12-10T13:00:00.000Z")
    }

    #[test]
    fn a_field_changed_on_one_side_takes_that_change() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.color = "blue".to_string();
        let mut remote = note(LATER);
        remote.title = "Market".to_string();

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.title, "Market");
        assert_eq!(merged.note.color, "blue");
        assert!(merged.conflict_copy.is_none());
        assert_eq!(merged.note.updated_at, LATER);
    }

    #[test]
    fn a_setting_changed_differently_on_both_sides_goes_to_the_newer_edit() {
        let base = note(BASE);
        let mut local = note(LATER);
        local.color = "blue".to_string();
        local.deleted_at = Some(LATER.to_string());
        let mut remote = note(EARLIER);
        remote.color = "green".to_string();

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.color, "blue");
        // Only this side trashed it
        assert_eq!(merged.note.deleted_at.as_deref(), Some(LATER));
        assert!(merged.conflict_copy.is_none());
    }

    #[test]
    fn tags_merge_as_sets() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.tags = vec!["ev".to_string(), "liste".to_string(), "acil".to_string()];
        let mut remote = note(LATER);
        remote.tags = vec!["ev".to_string(), "market".to_string()];

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tags, vec!["ev", "acil", "market"]);
    }

    #[test]
    fn different_tabs_edited_on_each_side_both_stay() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.tabs[0].content = "<p>Süt, yumurta</p>".to_string();
        let mut remote = note(LATER);
        remote.tabs[1].content = "<p>Ekmek, peynir</p>".to_string();

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tabs[0].content, "<p>Süt, yumurta</p>");
        assert_eq!(merged.note.tabs[1].content, "<p>Ekmek, peynir</p>");
        assert!(merged.conflict_copy.is_none());
    }

    #[test]
    fn the_same_tab_edited_differently_keeps_both_texts() {
        let mut base = note(BASE);
        base.reminder_at = Some("2026-12-11T09:00:00.000Z".to_string());
        let mut local = base.clone();
        local.updated_at = EARLIER.to_string();
        local.tabs[0].content = "<p>Burada yazdım</p>".to_string();
        let mut remote = base.clone();
        remote.updated_at = LATER.to_string();
        remote.tabs[0].content = "<p>Orada yazdım</p>".to_string();

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tabs[0].content, "<p>Burada yazdım</p>");
        // The reminder goes off once: on the merged note, not on the copy as well
        assert_eq!(merged.note.reminder_at, base.reminder_at);
        let copy = merged.conflict_copy.expect("a conflict copy");
        assert_eq!(copy.reminder_at, None);
        assert_eq!(copy.id, "new-1");
        assert_eq!(copy.title, "Yemek (çakışma)");
        assert!(copy.tags.iter().any(|tag| tag == CONFLICT_TAG));
        assert_eq!(copy.tabs[0].content, "<p>Orada yazdım</p>");
        // Its tabs get their own ids: tab ids are unique across all notes
        assert_eq!(copy.tabs[0].id, "new-2");
        assert_eq!(copy.tabs[1].id, "new-3");
    }

    #[test]
    fn the_same_edit_on_both_sides_is_no_conflict() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.tabs[0].content = "<p>Aynı</p>".to_string();
        let mut remote = note(LATER);
        remote.tabs[0].content = "<p>Aynı</p>".to_string();

        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tabs[0].content, "<p>Aynı</p>");
        assert!(merged.conflict_copy.is_none());
    }

    #[test]
    fn a_tab_removed_on_one_side_goes_unless_the_other_side_edited_it() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.title = "Yemekler".to_string();
        let mut remote = note(LATER);
        remote.tabs.retain(|tab| tab.id != "t2");
        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tabs.len(), 1);
        assert_eq!(merged.note.tabs[0].id, "t1");

        // Edited here after it was removed in the repo: it stays
        let mut local = note(EARLIER);
        local.tabs[1].content = "<p>Ekmek, simit</p>".to_string();
        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.note.tabs.len(), 2);
        assert_eq!(merged.note.tabs[1].content, "<p>Ekmek, simit</p>");
        assert!(merged.conflict_copy.is_none());
    }

    #[test]
    fn tabs_added_on_both_sides_are_all_kept_in_order() {
        let base = note(BASE);
        let mut local = note(EARLIER);
        local.tabs.push(tab("t3", "<p>Burada</p>", 2));
        let mut remote = note(LATER);
        remote.tabs.push(tab("t4", "<p>Orada</p>", 2));

        let merged = merge(Some(&base), &local, &remote);
        let order: Vec<&str> = merged.note.tabs.iter().map(|tab| tab.id.as_str()).collect();
        assert_eq!(order, vec!["t1", "t2", "t3", "t4"]);
        let positions: Vec<i32> = merged.note.tabs.iter().map(|tab| tab.position).collect();
        assert_eq!(positions, vec![0, 1, 2, 3]);
    }

    #[test]
    fn two_computers_that_never_synced_merge_without_losing_text() {
        // Same note, never synced between them (first sync of a second computer)
        let local = note(EARLIER);
        let remote = note(LATER);
        let merged = merge(None, &local, &remote);
        assert!(merged.conflict_copy.is_none());

        let mut remote = note(LATER);
        remote.tabs[1].content = "<p>Başka</p>".to_string();
        let merged = merge(None, &local, &remote);
        assert_eq!(merged.note.tabs[1].content, "<p>Ekmek</p>");
        assert_eq!(merged.conflict_copy.unwrap().tabs[1].content, "<p>Başka</p>");
    }
}
