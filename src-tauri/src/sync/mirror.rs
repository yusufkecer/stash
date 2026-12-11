//! A Markdown copy of each note in the repo's `read/` folder, so notes can be read on
//! GitHub. Only written, never read back: the JSON files are what syncs.

use super::model::{SyncNote, SYNC_SRC_PREFIX};
use crate::markdown::html_to_markdown;

pub const MIRROR_DIR: &str = "read/";
pub const INDEX_PATH: &str = "read/README.md";

/// A short, path-safe form of a note title.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.trim().chars() {
        let mapped = match c {
            'ç' | 'Ç' => Some('c'),
            'ğ' | 'Ğ' => Some('g'),
            'ı' | 'I' | 'İ' | 'i' => Some('i'),
            'ö' | 'Ö' => Some('o'),
            'ş' | 'Ş' => Some('s'),
            'ü' | 'Ü' => Some('u'),
            c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                dash = false;
            }
            None if !out.is_empty() && !dash => {
                out.push('-');
                dash = true;
            }
            None => {}
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "not".to_string()
    } else {
        out
    }
}

fn file_name(note: &SyncNote) -> String {
    format!("{}-{}.md", slug(&note.title), note.id)
}

/// Where a note's Markdown copy goes. Its title is part of the name, so a renamed note's
/// old copy is found by `is_mirror_of` and removed.
pub fn mirror_path(note: &SyncNote) -> String {
    format!("{MIRROR_DIR}{}", file_name(note))
}

pub fn is_mirror_of(path: &str, note_id: &str) -> bool {
    path.starts_with(MIRROR_DIR) && path.ends_with(&format!("-{note_id}.md"))
}

fn display_title(note: &SyncNote) -> String {
    let title = note.title.trim();
    if title.is_empty() {
        "Başlıksız not".to_string()
    } else {
        title.to_string()
    }
}

/// A note as Markdown. Images point at the repo's attachments folder, so GitHub shows them.
pub fn note_markdown(note: &SyncNote) -> String {
    let mut out = format!("# {}\n\n", display_title(note));
    let mut facts: Vec<String> = Vec::new();
    if !note.tags.is_empty() {
        facts.push(
            note.tags
                .iter()
                .map(|tag| format!("#{tag}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    if note.is_archived {
        facts.push("Arşivde".to_string());
    }
    if let Some(reminder) = &note.reminder_at {
        facts.push(format!("Hatırlatıcı: {reminder}"));
    }
    facts.push(format!("Güncelleme: {}", note.updated_at));
    out.push_str(&format!("> {}\n\n", facts.join(" · ")));

    let many_tabs = note.tabs.len() > 1;
    for tab in &note.tabs {
        if many_tabs {
            out.push_str(&format!("## {}\n\n", tab.title.trim()));
        }
        let html = tab.content.replace(SYNC_SRC_PREFIX, "../attachments/");
        let body = html_to_markdown(&html);
        let body = body.trim();
        if !body.is_empty() {
            out.push_str(body);
            out.push_str("\n\n");
        }
    }
    out.push_str("---\n_Stash bu dosyayı kendisi yazar: burada yapılan değişiklikler uygulamaya geri gelmez._\n");
    out
}

/// The list of notes shown on the repo's `read/` page: open notes first (most recently
/// edited at the top), then archived ones. Trashed notes are left out.
pub fn index_markdown(notes: &[SyncNote]) -> String {
    let mut live: Vec<&SyncNote> = notes.iter().filter(|n| n.deleted_at.is_none()).collect();
    live.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    let mut out = String::from("# Stash notları\n\n");
    for note in live.iter().filter(|n| !n.is_archived) {
        out.push_str(&index_line(note));
    }
    let archived: Vec<&SyncNote> = live.iter().copied().filter(|n| n.is_archived).collect();
    if !archived.is_empty() {
        out.push_str("\n## Arşiv\n\n");
        for note in archived {
            out.push_str(&index_line(note));
        }
    }
    out
}

fn index_line(note: &SyncNote) -> String {
    let tags = if note.tags.is_empty() {
        String::new()
    } else {
        format!(
            " — {}",
            note.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ")
        )
    };
    format!("- [{}]({}){}\n", display_title(note), file_name(note), tags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::model::SyncTab;

    fn note(title: &str) -> SyncNote {
        SyncNote {
            id: "abc-123".to_string(),
            title: title.to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec!["ev".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            is_locked: false,
            is_obscured: false,
            created_at: "2026-12-01T10:00:00.000Z".to_string(),
            updated_at: "2026-12-10T10:00:00.000Z".to_string(),
            tabs: vec![SyncTab {
                id: "t1".to_string(),
                title: "Sayfa 1".to_string(),
                content: "<p>Süt</p><p><img src=\"stash-sync://attachments/a1.png\"></p>".to_string(),
                position: 0,
            }],
        }
    }

    #[test]
    fn titles_become_short_safe_file_names() {
        assert_eq!(slug("Çarşı Listesi: Şubat!"), "carsi-listesi-subat");
        assert_eq!(slug("  "), "not");
        assert_eq!(mirror_path(&note("Yemek")), "read/yemek-abc-123.md");
        assert!(is_mirror_of("read/eski-ad-abc-123.md", "abc-123"));
        assert!(!is_mirror_of("notes/abc-123.json", "abc-123"));
    }

    #[test]
    fn a_note_reads_as_markdown_with_its_images() {
        let text = note_markdown(&note("Yemek"));
        assert!(text.starts_with("# Yemek\n"));
        assert!(text.contains("#ev"));
        assert!(text.contains("Süt"));
        assert!(text.contains("../attachments/a1.png"));
    }

    #[test]
    fn the_index_lists_live_notes_and_leaves_out_the_trash() {
        let mut trashed = note("Çöp");
        trashed.id = "gone".to_string();
        trashed.deleted_at = Some("2026-12-10T11:00:00.000Z".to_string());
        let index = index_markdown(&[note("Yemek"), trashed]);
        assert!(index.contains("[Yemek](yemek-abc-123.md)"));
        assert!(!index.contains("gone"));
    }

    #[test]
    fn secret_values_stay_masked_in_the_markdown_copy() {
        let mut secret = note("Wi-Fi");
        secret.tabs[0].content =
            "<p>Şifre: <span data-type=\"copyable\" data-secret=\"true\">hunter2</span></p>".to_string();
        let text = note_markdown(&secret);
        assert!(!text.contains("hunter2"));
        assert!(text.contains(crate::markdown::SECRET_MASK));
    }
}
