use chrono::{DateTime, SecondsFormat, Utc};
use std::borrow::Cow;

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

/// Locale-independent case folding for search and tag matching:
/// folds `İ`, `I`, `ı`, and `i` all to `i` so English (`IDEAS` <-> `ideas`)
/// and Turkish (`Işık` <-> `ışık`, `İstanbul` <-> `istanbul`) match reliably.
pub fn fold_for_match(input: &str) -> String {
    input.replace(['İ', 'I', 'ı'], "i").to_lowercase()
}

/// Normalizes note tags using the active UI locale (`"en"` keeps ASCII `I` -> `i`;
/// `"tr"` maps `I` -> `ı` and `İ` -> `i`), deduplicating via `fold_for_match`
/// with a 28-character limit and max 10 tags.
pub fn normalize_tags_for_locale(raw: Vec<String>, locale: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let is_en = locale == "en";
    for item in raw {
        let stripped = item.trim().trim_start_matches('#').trim();
        let cleaned = if is_en {
            stripped.replace('İ', "i").to_lowercase()
        } else {
            stripped.replace('İ', "i").replace('I', "ı").to_lowercase()
        };
        if cleaned.is_empty() || cleaned.chars().count() > 28 {
            continue;
        }
        let fold_key = fold_for_match(&cleaned);
        if seen.insert(fold_key) {
            out.push(cleaned);
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

/// Replaces each tag with the spelling already in use when one folds to the same key, so the
/// same word never splits into two tags because the UI locale changed (`ıdeas` vs `ideas`).
pub fn canonicalize_tags(tags: Vec<String>, known: &[String]) -> Vec<String> {
    let known_by_fold: std::collections::HashMap<String, &String> = known
        .iter()
        .map(|tag| (fold_for_match(tag), tag))
        .collect();
    tags.into_iter()
        .map(|tag| match known_by_fold.get(&fold_for_match(&tag)) {
            Some(existing) => (*existing).clone(),
            None => tag,
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    Right,
    /// The top edge of the screen: the tab lies flat and the note opens downwards.
    Top,
}

impl DockSide {
    pub fn as_str(&self) -> &'static str {
        match self {
            DockSide::Left => "left",
            DockSide::Right => "right",
            DockSide::Top => "top",
        }
    }

    pub fn from_str(val: &str) -> Option<Self> {
        match val {
            "left" => Some(DockSide::Left),
            "right" => Some(DockSide::Right),
            "top" => Some(DockSide::Top),
            _ => None,
        }
    }
}

/// A docked note whose edge tab may be drawn on a rail (see `windows::rail`).
#[derive(Debug, Clone, PartialEq)]
pub struct DockedTab {
    pub id: String,
    pub title: String,
    pub color: String,
    pub side: DockSide,
    pub x: f64,
    pub y: f64,
    pub opacity: f64,
    pub has_reminder: bool,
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
    /// "Keep open": the note cannot be closed/hidden from its own window (the X button is hidden
    /// and `close_note` refuses). `serde(default)` keeps older JSON backups importable.
    #[serde(default)]
    pub keep_open: bool,
    /// "Hidden": the note's content is blurred until it is shown, and previews of it (Hub,
    /// command palette) are hidden. Screen privacy only: the text is stored as usual.
    #[serde(default)]
    pub is_obscured: bool,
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
pub struct NoteTabSummary {
    pub id: String,
    pub title: String,
    pub plain_text: String,
    /// The tab's first lines with their kind, for the Hub card (see `build_note_preview`)
    #[serde(default)]
    pub preview: Vec<PreviewLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteSummary {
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
    pub tab_count: usize,
    pub tabs: Vec<NoteTabSummary>,
    pub checklist_done: usize,
    pub checklist_total: usize,
    pub created_at: String,
    pub updated_at: String,
    pub window: NoteWindowState,
}

/// Counts completed and total TipTap task items in an HTML document string.
/// Matches `src/lib/checklist.ts::countChecklistProgress`: only real `<li ... data-type="taskItem" ...>`
/// opening tags are counted, `data-checked="true|false"` is read from within that same opening tag,
/// and matching is ASCII case-insensitive (ignoring literal text inside `<pre><code>`).
pub fn count_checklist_progress(html: &str) -> (usize, usize) {
    if html.is_empty() {
        return (0, 0);
    }

    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut done = 0usize;
    let mut total = 0usize;

    while i + 3 < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }

        // Match `<li` followed by ASCII whitespace or `>` (case-insensitive)
        let is_li = bytes[i + 1].eq_ignore_ascii_case(&b'l')
            && bytes[i + 2].eq_ignore_ascii_case(&b'i')
            && (bytes[i + 3].is_ascii_whitespace() || bytes[i + 3] == b'>');

        if !is_li {
            i += 1;
            continue;
        }

        // Locate the closing `>` of this opening tag, respecting single/double-quoted attribute values
        let tag_start = i + 3;
        let mut j = tag_start;
        let mut quote: Option<u8> = None;
        while j < len {
            let b = bytes[j];
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'>' {
                break;
            }
            j += 1;
        }

        if j >= len {
            break;
        }

        let attrs = &html[tag_start..j];
        if let Some(is_checked) = parse_task_item_attrs(attrs) {
            total += 1;
            if is_checked {
                done += 1;
            }
        }

        i = j + 1;
    }

    (done, total)
}

/// At most this many lines are kept: a Hub card shows only the start of a note.
pub const PREVIEW_MAX_LINES: usize = 6;
/// Each preview line is cut to this many characters.
pub const PREVIEW_MAX_LINE_CHARS: usize = 140;

/// What a preview line is; serialized lowercase (`"task"`, `"code"`...) for the Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewKind {
    Heading,
    Text,
    Bullet,
    Task,
    Code,
}

/// One line of a note's start as the Hub draws it; `checked` is set on done checklist items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewLine {
    pub kind: PreviewKind,
    pub text: String,
    #[serde(default)]
    pub checked: bool,
}

/// Decodes the entities TipTap writes; text without any is returned as is, unallocated.
pub(crate) fn decode_html_entities(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let decoded = after
            .find(';')
            .filter(|&semi| semi > 0 && semi <= 10)
            .and_then(|semi| {
                let body = &after[..semi];
                let ch = if let Some(num) = body.strip_prefix('#') {
                    let code = match num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                        Some(hex) if hex.bytes().all(|b| b.is_ascii_hexdigit()) && !hex.is_empty() => {
                            u32::from_str_radix(hex, 16).ok()
                        }
                        Some(_) => None,
                        None if num.bytes().all(|b| b.is_ascii_digit()) && !num.is_empty() => {
                            num.parse::<u32>().ok()
                        }
                        None => None,
                    };
                    code.filter(|&c| c > 0).and_then(char::from_u32)
                } else {
                    match body.to_ascii_lowercase().as_str() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        "nbsp" => Some(' '),
                        _ => None,
                    }
                };
                ch.map(|c| (c, semi))
            });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn cut_preview_line(mut text: String) -> String {
    if let Some((byte_idx, _)) = text.char_indices().nth(PREVIEW_MAX_LINE_CHARS) {
        text.truncate(byte_idx);
    }
    text
}

/// True for the attributes of a `<span data-type="copyable" data-secret="true">` tag.
fn preview_is_secret(attrs: &str) -> bool {
    let compact: String = attrs
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace('\'', "\"");
    compact.contains("data-type=\"copyable\"") && compact.contains("data-secret=\"true\"")
}

/// `Some(checked)` for a TipTap task item's opening-tag attributes, `None` for other list items.
fn preview_task_checked(attrs: &str) -> Option<bool> {
    let compact: String = attrs
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !compact.contains("data-type=\"taskitem\"") && !compact.contains("data-type='taskitem'") {
        return None;
    }
    Some(compact.contains("data-checked=\"true\"") || compact.contains("data-checked='true'"))
}

struct PreviewBuilder {
    lines: Vec<PreviewLine>,
    kind: PreviewKind,
    checked: bool,
    buf: String,
}

impl PreviewBuilder {
    fn full(&self) -> bool {
        self.lines.len() >= PREVIEW_MAX_LINES
    }

    fn flush(&mut self) {
        if !self.buf.trim().is_empty() && !self.full() {
            let text = self.buf.split_whitespace().collect::<Vec<_>>().join(" ");
            self.lines.push(PreviewLine {
                kind: self.kind,
                text: cut_preview_line(text),
                checked: self.kind == PreviewKind::Task && self.checked,
            });
        }
        self.buf.clear();
        self.kind = PreviewKind::Text;
        self.checked = false;
    }

    fn flush_code(&mut self, block: &str) {
        let replaced = block.replace('\t', "  ");
        let mut code_lines: Vec<&str> = replaced.split('\n').collect();
        while code_lines.last().is_some_and(|l| l.trim().is_empty()) {
            code_lines.pop();
        }
        let start = code_lines
            .iter()
            .position(|l| !l.trim().is_empty())
            .unwrap_or(code_lines.len());
        for line in &code_lines[start..] {
            if self.full() {
                break;
            }
            self.lines.push(PreviewLine {
                kind: PreviewKind::Code,
                text: cut_preview_line(line.trim_end().to_string()),
                checked: false,
            });
        }
    }
}

/// Builds the first few lines of a note from its editor HTML, keeping what each line is
/// (heading, paragraph, list item, checklist item and whether it is done, code), so the Hub
/// can draw them without the note's HTML. Mirrors `src/lib/notePreview.ts::buildNotePreview`.
pub fn build_note_preview(html: &str) -> Vec<PreviewLine> {
    let mut b = PreviewBuilder {
        lines: Vec::new(),
        kind: PreviewKind::Text,
        checked: false,
        buf: String::new(),
    };
    if html.is_empty() {
        return b.lines;
    }

    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut code: Option<String> = None;
    // Inside a secret value: how many spans are open, its own included. Its text is left out
    let mut secret_depth = 0usize;
    let mut i = 0usize;

    while i < len && !b.full() {
        let lt = html[i..].find('<').map(|p| p + i);
        let text_end = lt.unwrap_or(len);
        if text_end > i && secret_depth == 0 {
            let text = decode_html_entities(&html[i..text_end]);
            match code.as_mut() {
                Some(c) => c.push_str(&text),
                None => b.buf.push_str(&text),
            }
        }
        let Some(lt) = lt else {
            break;
        };

        // Find the end of the tag, skipping `>` inside quoted attribute values
        let mut j = lt + 1;
        let mut quote: Option<u8> = None;
        while j < len {
            let ch = bytes[j];
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == b'"' || ch == b'\'' {
                quote = Some(ch);
            } else if ch == b'>' {
                break;
            }
            j += 1;
        }
        if j >= len {
            break;
        }

        let raw = &html[lt + 1..j];
        i = j + 1;
        let closing = raw.starts_with('/');
        let rest = (if closing { &raw[1..] } else { raw }).trim_start();
        let name_len = rest.bytes().take_while(|c| c.is_ascii_alphanumeric()).count();
        if name_len == 0 || !rest.as_bytes()[0].is_ascii_alphabetic() {
            continue;
        }
        let name = rest[..name_len].to_ascii_lowercase();
        let attrs = &rest[name_len..];

        if name == "span" {
            if closing {
                secret_depth = secret_depth.saturating_sub(1);
            } else if secret_depth > 0 {
                secret_depth += 1;
            } else if preview_is_secret(attrs) {
                b.buf.push_str(crate::markdown::SECRET_MASK);
                secret_depth = 1;
            }
        }

        if code.is_some() {
            if closing && name == "pre" {
                let block = code.take().unwrap_or_default();
                b.flush_code(&block);
            } else if name == "br" {
                if let Some(c) = code.as_mut() {
                    c.push('\n');
                }
            }
            continue;
        }

        match name.as_str() {
            "br" => b.buf.push(' '),
            "pre" if !closing => {
                b.flush();
                code = Some(String::new());
            }
            "ul" | "ol" | "blockquote" | "hr" | "table" | "tr" | "pre" => b.flush(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                b.flush();
                if !closing {
                    b.kind = PreviewKind::Heading;
                }
            }
            "li" => {
                b.flush();
                if !closing {
                    match preview_task_checked(attrs) {
                        Some(done) => {
                            b.kind = PreviewKind::Task;
                            b.checked = done;
                        }
                        None => b.kind = PreviewKind::Bullet,
                    }
                }
            }
            // The first paragraph of a list item belongs to the item; later ones are their own lines
            "p" => {
                if closing || !b.buf.trim().is_empty() {
                    b.flush();
                }
            }
            _ => {}
        }
    }
    if let Some(c) = code.take() {
        b.flush_code(&c);
    }
    b.flush();
    b.lines
}

fn parse_task_item_attrs(attrs: &str) -> Option<bool> {
    let bytes = attrs.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut is_task_item = false;
    let mut checked: Option<bool> = None;

    while i < len {
        // Skip whitespace
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        // Read attribute name
        let name_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &attrs[name_start..i];

        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                break;
            }
            let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                let slice = &attrs[v_start..i];
                if i < len {
                    i += 1;
                }
                Some(slice)
            } else {
                // Unquoted attribute value — skip (TS regex requires quoted `["']...["']`)
                while i < len && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                None
            };

            if let Some(v) = val {
                if name.eq_ignore_ascii_case("data-type") && v.eq_ignore_ascii_case("taskitem") {
                    is_task_item = true;
                } else if name.eq_ignore_ascii_case("data-checked") {
                    if v.eq_ignore_ascii_case("true") {
                        checked = Some(true);
                    } else if v.eq_ignore_ascii_case("false") {
                        checked = Some(false);
                    }
                }
            }
        } else if i == name_start {
            i += 1;
        }
    }

    if is_task_item {
        checked
    } else {
        None
    }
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

    // Same cases as src/lib/notePreview.test.ts
    fn line(kind: PreviewKind, text: &str, checked: bool) -> PreviewLine {
        PreviewLine {
            kind,
            text: text.to_string(),
            checked,
        }
    }

    fn task_html(text: &str, checked: bool) -> String {
        format!(
            "<li data-type=\"taskItem\" data-checked=\"{checked}\"><label><input type=\"checkbox\"{}><span></span></label><div><p>{text}</p></div></li>",
            if checked { " checked=\"checked\"" } else { "" }
        )
    }

    fn texts(lines: &[PreviewLine]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn preview_kind_serializes_lowercase_for_the_hub() {
        let json = serde_json::to_string(&line(PreviewKind::Task, "a", true)).unwrap();
        assert_eq!(json, r#"{"kind":"task","text":"a","checked":true}"#);
    }

    #[test]
    fn preview_keeps_headings_paragraphs_and_list_items_apart() {
        let html = "<h2>Plan</h2><p>Ship the <strong>edge</strong> polish.</p>\
                    <ul><li><p>First</p></li><li><p>Second</p></li></ul>";
        assert_eq!(
            build_note_preview(html),
            vec![
                line(PreviewKind::Heading, "Plan", false),
                line(PreviewKind::Text, "Ship the edge polish.", false),
                line(PreviewKind::Bullet, "First", false),
                line(PreviewKind::Bullet, "Second", false),
            ]
        );
    }

    #[test]
    fn preview_marks_checklist_items_done_or_open() {
        let html = format!(
            "<ul data-type=\"taskList\">{}{}</ul>",
            task_html("Bump version", true),
            task_html("Tag release", false)
        );
        assert_eq!(
            build_note_preview(&html),
            vec![line(PreviewKind::Task, "Bump version", true), line(PreviewKind::Task, "Tag release", false)]
        );
    }

    #[test]
    fn preview_keeps_code_line_by_line_with_entities_decoded() {
        let html = "<pre><code class=\"language-ts\">function f&lt;T&gt;() {\n\treturn 1 &amp;&amp; 2;\n}\n</code></pre><p>After</p>";
        assert_eq!(
            build_note_preview(html),
            vec![
                line(PreviewKind::Code, "function f<T>() {", false),
                line(PreviewKind::Code, "  return 1 && 2;", false),
                line(PreviewKind::Code, "}", false),
                line(PreviewKind::Text, "After", false),
            ]
        );
    }

    #[test]
    fn preview_puts_nested_items_on_their_own_lines() {
        let html = "<ul><li><p>Parent</p><ul><li><p>Child</p></li></ul></li><li><p>Next</p></li></ul>";
        assert_eq!(texts(&build_note_preview(html)), vec!["Parent", "Child", "Next"]);
    }

    #[test]
    fn preview_skips_empty_paragraphs_and_collapses_spaces() {
        let html = "<p></p><p>  a&nbsp;&nbsp;b  </p><p><br></p><p>c<br>d</p>";
        assert_eq!(texts(&build_note_preview(html)), vec!["a b", "c d"]);
    }

    #[test]
    fn preview_does_not_read_checklist_markup_inside_code() {
        let html = "<pre><code>&lt;li data-type=\"taskItem\" data-checked=\"true\"&gt;</code></pre>";
        assert_eq!(
            build_note_preview(html),
            vec![line(PreviewKind::Code, "<li data-type=\"taskItem\" data-checked=\"true\">", false)]
        );
    }

    #[test]
    fn preview_stops_after_the_first_lines_and_cuts_long_ones() {
        let html: String = (0..20).map(|i| format!("<p>Line {i}</p>")).collect();
        assert_eq!(build_note_preview(&html).len(), PREVIEW_MAX_LINES);

        let long = format!("<p>{}</p>", "ş".repeat(500));
        assert_eq!(build_note_preview(&long)[0].text.chars().count(), PREVIEW_MAX_LINE_CHARS);
    }

    #[test]
    fn preview_handles_empty_plain_and_broken_html() {
        assert!(build_note_preview("").is_empty());
        assert_eq!(build_note_preview("just text"), vec![line(PreviewKind::Text, "just text", false)]);
        assert_eq!(
            build_note_preview("<p title=\"a > b\">ok</p><p>unclosed"),
            vec![line(PreviewKind::Text, "ok", false), line(PreviewKind::Text, "unclosed", false)]
        );
        assert_eq!(build_note_preview("<p>cut <a href='x"), vec![line(PreviewKind::Text, "cut", false)]);
    }

    #[test]
    fn preview_keeps_the_text_of_links_chips_and_marks() {
        let html = "<p>See <a href=\"https://x.dev\">docs</a>, <span data-file-chip=\"\" data-path=\"C:\\a.pdf\">a.pdf</span> and <mark>this</mark></p>";
        assert_eq!(build_note_preview(html)[0].text, "See docs, a.pdf and this");
    }

    #[test]
    fn window_state_from_an_older_backup_is_not_hidden() {
        // Backups written before "keep open" and "hidden" existed still import
        let json = r#"{
            "x": 10.0, "y": 20.0, "width": 340.0, "height": 370.0,
            "is_pinned": false, "is_open": true, "is_collapsed": false, "is_locked": false,
            "dock_side": null, "opacity": 0.9, "font_scale": 1.0
        }"#;
        let window: NoteWindowState = serde_json::from_str(json).unwrap();
        assert!(!window.is_obscured);
        assert!(!window.keep_open);

        // And the flag survives a round trip through JSON (export, then import)
        let mut hidden = window.clone();
        hidden.is_obscured = true;
        let back: NoteWindowState =
            serde_json::from_str(&serde_json::to_string(&hidden).unwrap()).unwrap();
        assert!(back.is_obscured);
    }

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
    fn count_checklist_progress_matches_ts_semantics_and_ignores_code_blocks() {
        let html = concat!(
            "<ul data-type=\"taskList\">",
            "<li data-type=\"taskItem\" data-checked=\"true\"><p>A</p></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><p>B</p></li>",
            "<LI DATA-TYPE='taskItem' DATA-CHECKED='TRUE'><p>C</p></LI>",
            "</ul>",
            "<pre><code>&lt;div data-checked=\"true\"&gt;not a task&lt;/div&gt;</code></pre>"
        );
        assert_eq!(count_checklist_progress(html), (2, 3));
        assert_eq!(
            count_checklist_progress("<pre><code>data-checked=\"true\"</code></pre>"),
            (0, 0)
        );
        assert_eq!(count_checklist_progress("<p>Sadece metin</p>"), (0, 0));
    }

    #[test]
    fn fold_for_match_and_locale_aware_tag_normalization_handle_tr_and_en() {
        assert_eq!(fold_for_match("IDEAS"), "ideas");
        assert_eq!(fold_for_match("Işık"), "işik");
        assert_eq!(fold_for_match("ışık"), "işik");
        assert_eq!(fold_for_match("İstanbul"), "istanbul");

        assert_eq!(
            normalize_tags_for_locale(vec!["#IDEAS".to_string(), "ideas".to_string()], "en"),
            vec!["ideas".to_string()]
        );
        assert_eq!(
            normalize_tags_for_locale(vec!["#Işık".to_string(), "ışık".to_string()], "tr"),
            vec!["ışık".to_string()]
        );
    }

    #[test]
    fn canonicalize_tags_reuses_existing_spelling_across_locales() {
        let known = vec!["ıdeas".to_string(), "iş".to_string()];
        assert_eq!(
            canonicalize_tags(vec!["ideas".to_string(), "yeni".to_string()], &known),
            vec!["ıdeas".to_string(), "yeni".to_string()]
        );
        assert_eq!(
            canonicalize_tags(vec!["IŞ".to_string()], &known),
            vec!["iş".to_string()]
        );
    }

    #[test]
    fn dock_side_round_trip() {
        assert_eq!(DockSide::Left.as_str(), "left");
        assert_eq!(DockSide::Right.as_str(), "right");
        assert_eq!(DockSide::from_str("left"), Some(DockSide::Left));
        assert_eq!(DockSide::from_str("right"), Some(DockSide::Right));
        assert_eq!(DockSide::from_str("top"), Some(DockSide::Top));
        assert_eq!(DockSide::from_str("bottom"), None);
        assert_eq!(DockSide::from_str(""), None);
    }

    #[test]
    fn secret_values_are_masked_in_the_preview() {
        let html = concat!(
            "<p>Pin: <span data-type=\"copyable\" data-secret=\"true\">",
            "<span style=\"color: red\">12</span>34</span> ok ",
            "<span data-type=\"copyable\">open</span></p>"
        );
        let mask = crate::markdown::SECRET_MASK;
        assert_eq!(texts(&build_note_preview(html)), vec![format!("Pin: {mask} ok open").as_str()]);
    }
}
