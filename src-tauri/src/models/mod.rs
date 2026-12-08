use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

pub fn utc_now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn normalize_iso(input: &str) -> String {
    DateTime::parse_from_rfc3339(input)
        .map(|dt| {
            dt.with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true)
        })
        .unwrap_or_else(|_| input.to_string())
}

/// Normalizes note tags with Turkish-aware lowercasing (`İ` -> `i`, `I` -> `ı`),
/// character-based length validation (max 28 chars), deduplication, and max 10 tags.
pub fn normalize_tags(raw: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in raw {
        let cleaned = item
            .trim()
            .trim_start_matches('#')
            .trim()
            .replace('İ', "i")
            .replace('I', "ı")
            .to_lowercase();
        if cleaned.is_empty() || cleaned.chars().count() > 28 {
            continue;
        }
        if seen.insert(cleaned.clone()) {
            out.push(cleaned);
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    Right,
}

impl DockSide {
    pub fn as_str(&self) -> &'static str {
        match self {
            DockSide::Left => "left",
            DockSide::Right => "right",
        }
    }

    pub fn from_str(val: &str) -> Option<Self> {
        match val {
            "left" => Some(DockSide::Left),
            "right" => Some(DockSide::Right),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteWindowState {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub is_pinned: bool,
    pub is_open: bool,
    pub is_collapsed: bool,
    pub is_locked: bool,
    pub dock_side: Option<DockSide>,
    pub opacity: f64,
    pub font_scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_collapse_height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_dock_bounds: Option<WindowBounds>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteTab {
    pub id: String,
    pub note_id: String,
    pub title: String,
    pub content: String,
    pub plain_text: String,
    pub position: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteRecord {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub title_color: Option<String>,
    pub color: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub is_archived: bool,
    pub deleted_at: Option<String>,
    pub reminder_at: Option<String>,
    pub reminder_notified: bool,
    pub active_tab_id: String,
    pub tabs: Vec<NoteTab>,
    pub created_at: String,
    pub updated_at: String,
    pub window: NoteWindowState,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CreateNoteInput {
    pub title: Option<String>,
    pub content: Option<String>,
    pub plain_text: Option<String>,
    pub color: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateTabContentInput {
    pub note_id: String,
    pub tab_id: String,
    pub note_title: Option<String>,
    pub content: String,
    pub plain_text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateStyleInput {
    pub id: String,
    pub color: Option<String>,
    pub title_color: Option<String>,
    pub clear_title_color: Option<bool>,
    pub opacity: Option<f64>,
    pub font_scale: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveImageInput {
    pub base64_data: String,
    pub mime_type: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_now_iso_uses_canonical_z_format() {
        let ts = utc_now_iso();
        assert!(ts.ends_with('Z'), "expected UTC Z suffix, got {ts}");
        assert!(
            DateTime::parse_from_rfc3339(&ts).is_ok(),
            "expected valid RFC3339 timestamp"
        );
    }

    #[test]
    fn normalize_iso_converts_timezone_offsets_to_utc_millis() {
        let normalized = normalize_iso("2026-12-08T21:30:00+03:00");
        assert_eq!(normalized, "2026-12-08T18:30:00.000Z");

        let already_utc = normalize_iso("2026-12-08T18:30:00.123Z");
        assert_eq!(already_utc, "2026-12-08T18:30:00.123Z");

        // Ordering check across converted offsets
        let earlier = normalize_iso("2026-12-08T21:00:00+03:00");
        let later = normalize_iso("2026-12-08T18:00:01Z");
        assert!(earlier < later);
    }

    #[test]
    fn dock_side_round_trip() {
        assert_eq!(DockSide::Left.as_str(), "left");
        assert_eq!(DockSide::Right.as_str(), "right");
        assert_eq!(DockSide::from_str("left"), Some(DockSide::Left));
        assert_eq!(DockSide::from_str("right"), Some(DockSide::Right));
        assert_eq!(DockSide::from_str("top"), None);
        assert_eq!(DockSide::from_str(""), None);
    }
}
