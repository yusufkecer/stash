//! Markdown in and out of the editor's HTML, for the MCP server.
//!
//! Notes are stored as the HTML TipTap writes (`note_tabs.content`), with the editor's plain
//! text beside it (`note_tabs.plain_text`). AI clients read and write Markdown instead:
//! `markdown_to_html` produces the same markup TipTap does (so the editor, the Hub previews
//! and the checklist counters read it like a note typed by hand), `html_to_markdown` turns a
//! stored note back into Markdown, and `plain_text_from_html` builds the plain text the way
//! the editor's `getText({ blockSeparator: "\n" })` does.
//!
//! Raw HTML in Markdown is shown as text, apart from the few tags the editor's own marks
//! need (`<u>`, a colored `<span>`, a colored `<mark>`), which are rebuilt from checked
//! values. Links keep only http(s) and mailto targets. Images load only from the app's own
//! attachments, from data inside the note, or from a source the note already showed; a
//! picture stored inside a note is written as a short `stash-image:` reference. A `file:`
//! link becomes a file chip only for a file the note already links to (web pages must not
//! plant shortcuts to local files through an assistant); others stay as text.

use std::cell::RefCell;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::OnceLock;

use crate::models::decode_html_entities;

const LINK_ATTRS: &str = r#"target="_blank" rel="noopener noreferrer nofollow""#;

/// What a secret value turns into wherever it is shown or derived outside the editor: plain
/// text (and so search, previews and export), Markdown for GitHub and for MCP clients. Always
/// the same length, so it does not give away how long the value is. Mirrors `SECRET_MASK` in
/// `src/lib/copyable.ts`.
pub const SECRET_MASK: &str = "••••••";
/// The opening tag of a value copied with one click, as the editor writes it.
const COPYABLE_OPEN: &str = r#"<span data-type="copyable">"#;
/// The start of a secret value's opening tag, before an optional ` data-ref="…"` and `>`.
const SECRET_OPEN_PREFIX: &str = r#"<span data-type="copyable" data-secret="true""#;

/// A secret value's `data-ref` in Markdown read through [`SecretMode::Ref`]: a hash of the
/// value (its inner HTML) and of `scope`, the tab it is in, keyed afresh each time Stash
/// starts. It names the value without giving it away (a short PIN cannot be worked back from
/// it, and the same password in two tabs gets two different refs), and it still finds the
/// right value when other secrets were added or removed since it was read. A value changed
/// since, or one from another tab, has no match.
fn secret_ref(scope: &str, value: &str) -> String {
    static KEYS: OnceLock<RandomState> = OnceLock::new();
    format!("{:016x}", KEYS.get_or_init(RandomState::new).hash_one((scope, value)))
}

/// True for a ref [`secret_ref`] can make: 16 lowercase hex digits.
fn is_secret_ref(r: &str) -> bool {
    r.len() == 16 && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Escapes text for HTML element content and double-quoted attribute values.
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Markdown -> HTML
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
    Task,
}

#[derive(Debug)]
struct ListItem {
    checked: bool,
    blocks: Vec<Block>,
}

#[derive(Debug)]
enum Block {
    /// Raw inline Markdown; lines are joined with `\n` (each one a line break)
    Paragraph(String),
    Heading(usize, String),
    Code { lang: String, text: String },
    Quote(Vec<Block>),
    Rule,
    List {
        kind: ListKind,
        start: u64,
        items: Vec<ListItem>,
    },
}

/// What a note already contains that Markdown may refer to again: image sources and the
/// paths of its file chips (see the module notes).
#[derive(Debug, Default, Clone)]
pub struct NoteAssets {
    images: Vec<String>,
    files: Vec<String>,
}

impl NoteAssets {
    /// Adds the images and file chips of one tab's HTML.
    pub fn collect(&mut self, html: &str) {
        fn walk(nodes: &[Node], assets: &mut NoteAssets) {
            for node in nodes {
                if let Node::Element(el) = node {
                    if el.name == "img" {
                        if let Some(src) = el.attr("src").filter(|s| !s.is_empty()) {
                            assets.images.push(src.to_string());
                        }
                    } else if el.name == "span" && el.attr_is("data-type", "file-chip") {
                        if let Some(path) = el.attr("path").or_else(|| el.attr("data-path")) {
                            if !path.is_empty() {
                                assets.files.push(path.to_string());
                            }
                        }
                    }
                    walk(&el.children, assets);
                }
            }
        }
        walk(&parse_html(html), self);
    }
}

thread_local! {
    /// The note `markdown_to_html_in_note` is writing into, for the image and chip checks.
    static NOTE_ASSETS: RefCell<NoteAssets> = RefCell::new(NoteAssets::default());
}

/// Clears `NOTE_ASSETS` when the conversion ends, even by a panic.
struct AssetsScope;

impl Drop for AssetsScope {
    fn drop(&mut self) {
        NOTE_ASSETS.with(|cell| *cell.borrow_mut() = NoteAssets::default());
    }
}

/// `markdown_to_html` for content going into an existing note: images and file chips the
/// note already has (`assets`) are kept.
pub fn markdown_to_html_in_note(markdown: &str, assets: &NoteAssets) -> String {
    NOTE_ASSETS.with(|cell| *cell.borrow_mut() = assets.clone());
    let _scope = AssetsScope;
    markdown_to_html(markdown)
}

/// Converts Markdown to the HTML TipTap writes for the same document.
pub fn markdown_to_html(markdown: &str) -> String {
    let normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let owned: Vec<String> = normalized.split('\n').map(expand_leading_tabs).collect();
    let lines: Vec<&str> = owned.iter().map(String::as_str).collect();
    let blocks = parse_blocks(&lines);
    let mut out = String::new();
    render_blocks(&blocks, &mut out);
    out
}

fn expand_leading_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(ch) = rest.chars().next() {
        match ch {
            '\t' => out.push_str("    "),
            ' ' => out.push(' '),
            _ => break,
        }
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn indent_of(line: &str) -> usize {
    line.bytes().take_while(|b| *b == b' ').count()
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

#[derive(Debug, Clone, Copy)]
struct Fence {
    ch: u8,
    len: usize,
    indent: usize,
}

fn fence_open(line: &str) -> Option<(Fence, String)> {
    let indent = indent_of(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = *rest.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|b| *b == ch).count();
    if len < 3 {
        return None;
    }
    let info = rest[len..].trim();
    if ch == b'`' && info.contains('`') {
        return None;
    }
    let lang: String = info
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#' | '.'))
        .collect();
    Some((Fence { ch, len, indent }, lang))
}

fn fence_closes(line: &str, fence: &Fence) -> bool {
    let indent = indent_of(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let run = rest.bytes().take_while(|b| *b == fence.ch).count();
    run >= fence.len && rest[run..].trim().is_empty()
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let indent = indent_of(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let level = rest.bytes().take_while(|b| *b == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with(' ') {
        return None;
    }
    let mut text = after.trim();
    // An optional closing run of #, after a space (or the whole text)
    let without_hashes = text.trim_end_matches('#');
    if without_hashes.is_empty() {
        text = "";
    } else if without_hashes.len() != text.len() && without_hashes.ends_with(' ') {
        text = without_hashes.trim_end();
    }
    Some((level, text))
}

fn is_rule(line: &str) -> bool {
    if indent_of(line) > 3 {
        return false;
    }
    let trimmed = line.trim();
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if !matches!(first, '-' | '*' | '_') {
        return false;
    }
    trimmed.chars().all(|c| c == first || c == ' ') && trimmed.chars().filter(|c| *c == first).count() >= 3
}

fn is_quote(line: &str) -> bool {
    indent_of(line) <= 3 && line.trim_start().starts_with('>')
}

fn strip_quote(line: &str) -> &str {
    let rest = &line.trim_start()[1..];
    rest.strip_prefix(' ').unwrap_or(rest)
}

#[derive(Debug, Clone, Copy)]
struct Marker<'a> {
    indent: usize,
    ordered: Option<u64>,
    content_offset: usize,
    checked: Option<bool>,
    text: &'a str,
}

impl Marker<'_> {
    fn kind(&self) -> ListKind {
        if self.checked.is_some() {
            ListKind::Task
        } else if self.ordered.is_some() {
            ListKind::Ordered
        } else {
            ListKind::Bullet
        }
    }
}

fn list_marker(line: &str) -> Option<Marker<'_>> {
    let indent = indent_of(line);
    let rest = &line[indent..];
    let bytes = rest.as_bytes();
    let (marker_len, ordered) = match bytes.first()? {
        b'-' | b'*' | b'+' => (1, None),
        b'0'..=b'9' => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if digits > 9 || !matches!(bytes.get(digits), Some(b'.') | Some(b')')) {
                return None;
            }
            (digits + 1, rest[..digits].parse::<u64>().ok())
        }
        _ => return None,
    };
    // The marker is followed by a space or ends the line
    let after = &rest[marker_len..];
    if !after.is_empty() && !after.starts_with(' ') {
        return None;
    }
    let spaces = after.bytes().take_while(|b| *b == b' ').count();
    let spaces = if after.trim().is_empty() || spaces > 4 { 1 } else { spaces };
    let content_offset = (indent + marker_len + spaces).min(line.len());
    let mut text = &line[content_offset..];

    let mut checked = None;
    let tb = text.as_bytes();
    if tb.len() >= 3 && tb[0] == b'[' && tb[2] == b']' && matches!(tb[1], b' ' | b'x' | b'X') {
        if tb.len() == 3 || tb[3] == b' ' {
            checked = Some(tb[1] != b' ');
            text = text[3..].trim_start();
        }
    }
    Some(Marker {
        indent,
        ordered,
        content_offset,
        checked,
        text,
    })
}

fn starts_block(line: &str) -> bool {
    fence_open(line).is_some()
        || heading(line).is_some()
        || is_rule(line)
        || is_quote(line)
        || list_marker(line).is_some()
}

fn setext_level(line: &str) -> Option<usize> {
    if indent_of(line) > 3 {
        return None;
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|c| c == '=') {
        Some(1)
    } else if trimmed.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

fn parse_blocks(lines: &[&str]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if is_blank(line) {
            i += 1;
            continue;
        }
        if let Some((fence, lang)) = fence_open(line) {
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && !fence_closes(lines[i], &fence) {
                let l = lines[i];
                let strip = indent_of(l).min(fence.indent);
                body.push(&l[strip..]);
                i += 1;
            }
            i += 1;
            blocks.push(Block::Code {
                lang,
                text: body.join("\n"),
            });
            continue;
        }
        if let Some((level, text)) = heading(line) {
            blocks.push(Block::Heading(level, text.to_string()));
            i += 1;
            continue;
        }
        if is_rule(line) {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if is_quote(line) {
            let mut inner = Vec::new();
            while i < lines.len() && is_quote(lines[i]) {
                inner.push(strip_quote(lines[i]));
                i += 1;
            }
            blocks.push(Block::Quote(parse_blocks(&inner)));
            continue;
        }
        if let Some(marker) = list_marker(line) {
            let (block, next) = parse_list(lines, i, marker);
            blocks.push(block);
            i = next;
            continue;
        }

        let mut para = vec![line.trim()];
        i += 1;
        let mut setext = None;
        while i < lines.len() && !is_blank(lines[i]) {
            if let Some(level) = setext_level(lines[i]) {
                setext = Some(level);
                i += 1;
                break;
            }
            if starts_block(lines[i]) {
                break;
            }
            para.push(lines[i].trim());
            i += 1;
        }
        match setext {
            Some(level) => blocks.push(Block::Heading(level, para.join(" "))),
            None => blocks.push(Block::Paragraph(para.join("\n"))),
        }
    }
    blocks
}

fn parse_list(lines: &[&str], start: usize, first: Marker<'_>) -> (Block, usize) {
    let base = first.indent;
    let kind = first.kind();
    let list_start = first.ordered.unwrap_or(1);
    let mut items = Vec::new();
    let mut i = start;

    loop {
        let Some(marker) = list_marker(lines[i]) else {
            break;
        };
        let offset = marker.content_offset;
        let mut item_lines: Vec<&str> = vec![marker.text];
        i += 1;
        while i < lines.len() {
            let l = lines[i];
            if is_blank(l) {
                let mut j = i + 1;
                while j < lines.len() && is_blank(lines[j]) {
                    j += 1;
                }
                if j < lines.len() && indent_of(lines[j]) >= offset {
                    for _ in i..j {
                        item_lines.push("");
                    }
                    i = j;
                    continue;
                }
                break;
            }
            if indent_of(l) >= offset {
                item_lines.push(&l[offset..]);
                i += 1;
                continue;
            }
            if starts_block(l) {
                break;
            }
            // A lazy continuation line of the item's paragraph
            item_lines.push(l.trim_start());
            i += 1;
        }
        items.push(ListItem {
            checked: marker.checked.unwrap_or(false),
            blocks: parse_blocks(&item_lines),
        });

        // The next item of this list, possibly after blank lines
        let mut j = i;
        while j < lines.len() && is_blank(lines[j]) {
            j += 1;
        }
        match lines.get(j).and_then(|l| list_marker(l)) {
            Some(next) if next.indent >= base && next.indent < offset && next.kind() == kind => {
                i = j;
            }
            _ => break,
        }
    }

    (
        Block::List {
            kind,
            start: list_start,
            items,
        },
        i,
    )
}

/// The `<img>` tags of rendered inline HTML that holds nothing else (spaces aside).
fn only_images(inner: &str) -> Option<String> {
    let mut images = String::new();
    let mut rest = inner.trim_start();
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        if !rest.starts_with("<img ") {
            return None;
        }
        // Text is escaped, so the first `>` ends the tag
        let end = rest.find('>')? + 1;
        images.push_str(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    Some(images)
}

fn render_blocks(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(text) => {
                let mut inner = String::new();
                render_inline(text, &mut inner);
                match only_images(&inner) {
                    // Pictures are blocks of their own in the editor, not inside a paragraph
                    Some(images) => out.push_str(&images),
                    None => {
                        out.push_str("<p>");
                        out.push_str(&inner);
                        out.push_str("</p>");
                    }
                }
            }
            Block::Heading(level, text) => {
                out.push_str(&format!("<h{level}>"));
                render_inline(text, out);
                out.push_str(&format!("</h{level}>"));
            }
            Block::Code { lang, text } => {
                if lang.is_empty() {
                    out.push_str("<pre><code>");
                } else {
                    out.push_str(&format!("<pre><code class=\"language-{}\">", escape_html(lang)));
                }
                out.push_str(&escape_html(text));
                out.push_str("</code></pre>");
            }
            Block::Quote(inner) => {
                out.push_str("<blockquote>");
                if inner.is_empty() {
                    out.push_str("<p></p>");
                } else {
                    render_blocks(inner, out);
                }
                out.push_str("</blockquote>");
            }
            Block::Rule => out.push_str("<hr>"),
            Block::List { kind, start, items } => {
                match kind {
                    ListKind::Bullet => out.push_str("<ul>"),
                    ListKind::Ordered if *start != 1 => {
                        out.push_str(&format!("<ol start=\"{start}\">"))
                    }
                    ListKind::Ordered => out.push_str("<ol>"),
                    ListKind::Task => out.push_str("<ul data-type=\"taskList\">"),
                }
                for item in items {
                    if *kind == ListKind::Task {
                        out.push_str(&format!(
                            "<li data-checked=\"{}\" data-type=\"taskItem\"><label><input type=\"checkbox\"{}><span></span></label><div>",
                            item.checked,
                            if item.checked { " checked=\"checked\"" } else { "" }
                        ));
                        render_item_body(&item.blocks, out);
                        out.push_str("</div></li>");
                    } else {
                        out.push_str("<li>");
                        render_item_body(&item.blocks, out);
                        out.push_str("</li>");
                    }
                }
                out.push_str(match kind {
                    ListKind::Ordered => "</ol>",
                    _ => "</ul>",
                });
            }
        }
    }
}

/// A list item starts with a paragraph in TipTap's schema.
fn render_item_body(blocks: &[Block], out: &mut String) {
    if !matches!(blocks.first(), Some(Block::Paragraph(_))) {
        out.push_str("<p></p>");
    }
    render_blocks(blocks, out);
}

fn count_run(bytes: &[u8], at: usize, ch: u8) -> usize {
    bytes[at..].iter().take_while(|b| **b == ch).count()
}

/// Where the closing backtick run of exactly `len` starts, searching from `from`.
fn find_backtick_close(bytes: &[u8], from: usize, len: usize) -> Option<usize> {
    let mut j = from;
    while j < bytes.len() {
        if bytes[j] == b'`' {
            let run = count_run(bytes, j, b'`');
            if run == len {
                return Some(j);
            }
            j += run;
        } else {
            j += 1;
        }
    }
    None
}

/// `[label](destination "title")` starting at the `[`: the label, the destination and the
/// index just past the closing parenthesis.
fn parse_link(src: &str, open: usize) -> Option<(&str, &str, usize)> {
    let b = src.as_bytes();
    let n = b.len();
    let mut depth = 0usize;
    let mut j = open;
    let close = loop {
        if j >= n {
            return None;
        }
        match b[j] {
            b'\\' => {
                j += 2;
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    break j;
                }
            }
            _ => {}
        }
        j += 1;
    };
    if b.get(close + 1) != Some(&b'(') {
        return None;
    }
    let label = &src[open + 1..close];
    let mut k = close + 2;
    while k < n && b[k] == b' ' {
        k += 1;
    }
    let dest;
    if k < n && b[k] == b'<' {
        let end = src[k + 1..].find('>')? + k + 1;
        dest = &src[k + 1..end];
        if dest.contains('\n') {
            return None;
        }
        k = end + 1;
    } else {
        let start = k;
        let mut parens = 0usize;
        while k < n {
            match b[k] {
                b' ' | b'\n' => break,
                b'(' => parens += 1,
                b')' => {
                    if parens == 0 {
                        break;
                    }
                    parens -= 1;
                }
                b'\\' => k += 1,
                _ => {}
            }
            k += 1;
        }
        k = k.min(n);
        dest = &src[start..k];
    }
    while k < n && b[k] == b' ' {
        k += 1;
    }
    if k < n && (b[k] == b'"' || b[k] == b'\'') {
        let quote = b[k] as char;
        let end = src[k + 1..].find(quote)? + k + 1;
        k = end + 1;
        while k < n && b[k] == b' ' {
            k += 1;
        }
    }
    if k < n && b[k] == b')' {
        Some((label, dest, k + 1))
    } else {
        None
    }
}

/// `<https://...>` or `<mailto:...>` starting at the `<`.
fn parse_autolink(src: &str, open: usize) -> Option<(&str, usize)> {
    let rest = &src[open + 1..];
    let end = rest.find('>')?;
    let url = &rest[..end];
    if url.is_empty() || url.contains(' ') || url.contains('<') || url.contains('\n') {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        Some((url, open + 1 + end + 1))
    } else {
        None
    }
}

/// End of a bare http(s) URL starting at `start`, without trailing punctuation.
fn bare_url_end(src: &str, start: usize) -> usize {
    let rest = &src[start..];
    let len = rest
        .find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"')
        .unwrap_or(rest.len());
    let url = rest[..len].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'', '*', '_', '~']);
    start + url.len()
}

fn unescape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.peek() {
                if next.is_ascii_punctuation() {
                    out.push(*next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

enum Target {
    Web(String),
    File { path: String, is_dir: bool },
    None,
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

fn classify_target(dest: &str) -> Target {
    let raw = dest.trim();
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return Target::Web(unescape_markdown(raw));
    }
    // Windows paths are full of backslashes: they are taken as written, not unescaped
    if lower.starts_with("file:") {
        let rest = &raw[5..];
        let raw_path = match rest.strip_prefix("//") {
            // file://host/path: only an empty host (file:///) or localhost is this computer
            Some(after) => {
                let (host, path) = match after.find('/') {
                    Some(p) => (&after[..p], &after[p..]),
                    None => (after, ""),
                };
                if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                    return Target::None;
                }
                path
            }
            None => rest,
        };
        let b = raw_path.as_bytes();
        let raw_path = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            &raw_path[1..]
        } else {
            raw_path
        };
        let mut path = percent_decode(raw_path);
        let pb = path.as_bytes();
        if pb.len() >= 2 && pb[0].is_ascii_alphabetic() && pb[1] == b':' {
            path = path.replace('/', "\\");
        }
        // Network paths are refused by the app anyway
        if path.is_empty()
            || path.starts_with("\\\\")
            || path.starts_with("//")
            || path.starts_with("/\\")
        {
            return Target::None;
        }
        let is_dir = path.ends_with('\\') || path.ends_with('/');
        if is_dir && path.len() > 3 {
            path.pop();
        }
        return Target::File { path, is_dir };
    }
    Target::None
}

/// Images the app shows from its own attachments; anything else would load from the web.
fn is_local_image_src(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    lower.starts_with("stash-local://")
        || lower.starts_with("http://asset.localhost/")
        || lower.starts_with("https://asset.localhost/")
        || lower.starts_with("asset://localhost/")
}

fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).find(|part| !part.is_empty()).unwrap_or(path)
}

fn render_link(label: &str, dest: &str, out: &mut String) {
    match classify_target(dest) {
        Target::Web(url) => {
            out.push_str(&format!("<a {LINK_ATTRS} href=\"{}\">", escape_html(&url)));
            if label.trim().is_empty() {
                out.push_str(&escape_html(&url));
            } else {
                // No link inside a link
                render_inline_with(label, out, false);
            }
            out.push_str("</a>");
        }
        Target::File { path, is_dir } => {
            let label = unescape_markdown(label.trim());
            let known = NOTE_ASSETS.with(|cell| {
                cell.borrow()
                    .files
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(&path))
            });
            if !known {
                // Shown as text: the user can turn it into a chip by dropping the file in
                if !label.is_empty() && label != file_name_of(&path) {
                    out.push_str(&escape_html(&label));
                    out.push(' ');
                }
                out.push_str("<code>");
                out.push_str(&escape_html(&path));
                out.push_str("</code>");
                return;
            }
            let name = if label.is_empty() {
                file_name_of(&path).to_string()
            } else {
                label
            };
            out.push_str(&format!(
                "<span path=\"{}\" name=\"{}\" isdir=\"{}\" data-type=\"file-chip\"></span>",
                escape_html(&path),
                escape_html(&name),
                is_dir
            ));
        }
        Target::None => render_inline(label, out),
    }
}

/// How `html_to_markdown` writes an image stored inside the note (a `data:` URL): a short
/// reference instead of the whole picture, which `markdown_to_html_in_note` turns back.
const IMAGE_REF_PREFIX: &str = "stash-image:";

fn image_ref(src: &str) -> String {
    // FNV-1a (64 bit): the same reference for the same picture in every run and build
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in src.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{IMAGE_REF_PREFIX}{hash:016x}")
}

/// A picture written into the note itself (`data:image/...;base64,...`): it loads nothing.
fn is_inline_image_data(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("data:image/") else {
        return false;
    };
    let Some((kind, data)) = rest.split_once(";base64,") else {
        return false;
    };
    matches!(kind, "png" | "jpeg" | "jpg" | "gif" | "webp" | "bmp" | "avif")
        && !data.is_empty()
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// The `src` an image may use, or `None` when it would load from somewhere new.
fn allowed_image_src(src: &str) -> Option<String> {
    if is_local_image_src(src) || is_inline_image_data(src) {
        return Some(src.to_string());
    }
    NOTE_ASSETS.with(|cell| {
        let assets = cell.borrow();
        if src.starts_with(IMAGE_REF_PREFIX) {
            assets.images.iter().find(|known| image_ref(known) == src).cloned()
        } else {
            assets.images.iter().find(|known| known.as_str() == src).cloned()
        }
    })
}

fn render_image(alt: &str, dest: &str, out: &mut String) {
    let unescaped = unescape_markdown(dest.trim());
    let allowed = allowed_image_src(&unescaped).or_else(|| allowed_image_src(dest.trim()));
    if let Some(src) = allowed {
        let alt = unescape_markdown(alt);
        if alt.trim().is_empty() {
            out.push_str(&format!("<img src=\"{}\">", escape_html(&src)));
        } else {
            out.push_str(&format!(
                "<img src=\"{}\" alt=\"{}\">",
                escape_html(&src),
                escape_html(&alt)
            ));
        }
    } else if unescaped.starts_with(IMAGE_REF_PREFIX) {
        // A picture of another note, or one that is gone: only its description stays
        render_inline(alt, out);
    } else {
        // Images from new places are not loaded: they become a link to the picture
        render_link(alt, dest, out);
    }
}

/// An editor mark written as HTML (`<u>`, `<span style="color: …">`, `<mark>`) starting at
/// `i`: (opening HTML, closing tag, inner start, inner end, end). Only these exact forms are
/// read, and the opening tag is rebuilt from a checked color, never copied.
fn parse_style_tag(src: &str, i: usize) -> Option<(String, &'static str, usize, usize, usize)> {
    let rest = &src[i..];
    let gt = rest.find('>')?;
    let tag = &rest[..=gt];
    /// The value of a tag written exactly as `{prefix}value">`.
    fn attr<'a>(tag: &'a str, prefix: &str) -> Option<&'a str> {
        tag.strip_prefix(prefix)
            .and_then(|v| v.strip_suffix("\">"))
            .filter(|v| !v.contains('"'))
    }
    let (name, open) = if tag == "<u>" {
        ("u", "<u>".to_string())
    } else if tag == "<mark>" {
        ("mark", "<mark>".to_string())
    } else if let Some(style) = attr(tag, "<span style=\"") {
        let color = style_color(style)?;
        ("span", format!("<span style=\"color: {color}\">"))
    } else if tag == COPYABLE_OPEN {
        ("span", COPYABLE_OPEN.to_string())
    } else if let Some(rest) = tag.strip_prefix(SECRET_OPEN_PREFIX) {
        if rest == ">" {
            ("span", format!("{SECRET_OPEN_PREFIX}>"))
        } else {
            let r = attr(rest, " data-ref=\"").filter(|r| is_secret_ref(r))?;
            ("span", format!("{SECRET_OPEN_PREFIX} data-ref=\"{r}\">"))
        }
    } else if let Some(value) = attr(tag, "<mark data-color=\"") {
        let color = safe_css_color(value)?;
        (
            "mark",
            format!("<mark data-color=\"{color}\" style=\"background-color: {color}; color: inherit\">"),
        )
    } else {
        return None;
    };
    let close: &'static str = match name {
        "u" => "</u>",
        "span" => "</span>",
        _ => "</mark>",
    };
    let opener = format!("<{name}");
    let inner_start = i + gt + 1;
    let mut depth = 1usize;
    let mut j = inner_start;
    loop {
        let close_at = j + src[j..].find(close)?;
        // Tags of the same name opened in between close first
        depth += src[j..close_at]
            .match_indices(opener.as_str())
            .filter(|(k, _)| {
                matches!(
                    src.as_bytes().get(j + k + opener.len()),
                    Some(b'>') | Some(b' ')
                )
            })
            .count();
        depth -= 1;
        if depth == 0 {
            return Some((open, close, inner_start, close_at, close_at + close.len()));
        }
        j = close_at + close.len();
    }
}

/// A CSS color made only of safe characters: `#hex`, `rgb(…)`/`rgba(…)`/`hsl(…)`/`hsla(…)`
/// with numbers, or a color name. Anything else (quotes, `;`, `url(`) is refused.
fn safe_css_color(value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() || v.len() > 64 {
        return None;
    }
    let lower = v.to_ascii_lowercase();
    let ok = if let Some(hex) = v.strip_prefix('#') {
        matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else if let Some(open) = lower.find('(') {
        matches!(&lower[..open], "rgb" | "rgba" | "hsl" | "hsla")
            && lower.ends_with(')')
            && lower[open + 1..lower.len() - 1]
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',' | b'%' | b' ' | b'/'))
    } else {
        v.bytes().all(|b| b.is_ascii_alphabetic())
    };
    ok.then(|| v.to_string())
}

/// The value of the `color` declaration in a `style` attribute, if it is a safe color.
fn style_color(style: &str) -> Option<String> {
    style_value(style, "color")
}

fn style_value(style: &str, property: &str) -> Option<String> {
    style.split(';').find_map(|decl| {
        let (name, value) = decl.split_once(':')?;
        if name.trim().eq_ignore_ascii_case(property) {
            safe_css_color(value)
        } else {
            None
        }
    })
}

/// `**strong**`, `*em*`, `~~strike~~`, `==highlight==` starting at `i`:
/// (opening tags, closing tags, inner start, inner end, end).
fn parse_delimited(src: &str, i: usize) -> Option<(&'static str, &'static str, usize, usize, usize)> {
    let b = src.as_bytes();
    let n = b.len();
    let c = b[i];
    let run = count_run(b, i, c);
    let (len, open, close) = match (c, run) {
        (b'~', 2) => (2, "<s>", "</s>"),
        (b'=', 2) => (2, "<mark>", "</mark>"),
        (b'*' | b'_', 3) => (3, "<em><strong>", "</strong></em>"),
        (b'*' | b'_', 2) => (2, "<strong>", "</strong>"),
        (b'*' | b'_', 1) => (1, "<em>", "</em>"),
        _ => return None,
    };
    let inner_start = i + len;
    if inner_start >= n || b[inner_start].is_ascii_whitespace() {
        return None;
    }
    // `_` does not open or close inside a word (snake_case)
    if c == b'_' && i > 0 && b[i - 1].is_ascii_alphanumeric() {
        return None;
    }
    let mut j = inner_start + 1;
    while j < n {
        match b[j] {
            b'\\' => {
                j += 2;
                continue;
            }
            b'`' => {
                let r = count_run(b, j, b'`');
                j = find_backtick_close(b, j + r, r).map_or(j + r, |close| close + r);
                continue;
            }
            ch if ch == c => {
                let r = count_run(b, j, c);
                let after = j + r;
                let closes = r == len
                    && !b[j - 1].is_ascii_whitespace()
                    && (c != b'_' || after >= n || !b[after].is_ascii_alphanumeric());
                if closes {
                    return Some((open, close, inner_start, j, j + len));
                }
                j += r;
                continue;
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn render_inline(src: &str, out: &mut String) {
    render_inline_with(src, out, true);
}

/// Renders inline Markdown; `links` is off inside a link's own label.
fn render_inline_with(src: &str, out: &mut String, links: bool) {
    let b = src.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut text_start = 0;

    macro_rules! flush {
        () => {
            out.push_str(&escape_html(&src[text_start..i]));
        };
    }

    while i < n {
        match b[i] {
            b'\\' if i + 1 < n && b[i + 1] == b'\n' => {
                flush!();
                out.push_str("<br>");
                i += 2;
                text_start = i;
            }
            b'\\' if i + 1 < n && b[i + 1].is_ascii_punctuation() => {
                flush!();
                out.push_str(&escape_html(&src[i + 1..i + 2]));
                i += 2;
                text_start = i;
            }
            b'\n' => {
                flush!();
                out.push_str("<br>");
                i += 1;
                text_start = i;
            }
            b'`' => {
                let run = count_run(b, i, b'`');
                match find_backtick_close(b, i + run, run) {
                    Some(close) => {
                        flush!();
                        let raw = src[i + run..close].replace('\n', " ");
                        let code = if raw.len() >= 2
                            && raw.starts_with(' ')
                            && raw.ends_with(' ')
                            && !raw.trim().is_empty()
                        {
                            &raw[1..raw.len() - 1]
                        } else {
                            raw.as_str()
                        };
                        out.push_str("<code>");
                        out.push_str(&escape_html(code));
                        out.push_str("</code>");
                        i = close + run;
                        text_start = i;
                    }
                    None => i += run,
                }
            }
            b'!' if links && i + 1 < n && b[i + 1] == b'[' => match parse_link(src, i + 1) {
                Some((alt, dest, end)) => {
                    flush!();
                    render_image(alt, dest, out);
                    i = end;
                    text_start = i;
                }
                None => i += 1,
            },
            b'[' if links => match parse_link(src, i) {
                Some((label, dest, end)) => {
                    flush!();
                    render_link(label, dest, out);
                    i = end;
                    text_start = i;
                }
                None => i += 1,
            },
            b'<' => {
                if let Some((open, close, inner_start, inner_end, end)) = parse_style_tag(src, i) {
                    flush!();
                    out.push_str(&open);
                    render_inline_with(&src[inner_start..inner_end], out, links);
                    out.push_str(close);
                    i = end;
                    text_start = i;
                } else if let Some((url, end)) = links.then(|| parse_autolink(src, i)).flatten() {
                    flush!();
                    render_link("", url, out);
                    i = end;
                    text_start = i;
                } else {
                    i += 1;
                }
            }
            b'h' if links
                && (i == 0 || b[i - 1].is_ascii_whitespace() || b[i - 1] == b'(')
                && (src[i..].starts_with("https://") || src[i..].starts_with("http://")) =>
            {
                let end = bare_url_end(src, i);
                let url = &src[i..end];
                if url.len() > "https://".len() {
                    flush!();
                    render_link("", url, out);
                    i = end;
                    text_start = i;
                } else {
                    i += 1;
                }
            }
            b'*' | b'_' | b'~' | b'=' => match parse_delimited(src, i) {
                Some((open, close, inner_start, inner_end, end)) => {
                    flush!();
                    out.push_str(open);
                    render_inline_with(&src[inner_start..inner_end], out, links);
                    out.push_str(close);
                    i = end;
                    text_start = i;
                }
                None => i += count_run(b, i, b[i]),
            },
            _ => i += 1,
        }
    }
    flush!();
}

// ---------------------------------------------------------------------------------------
// HTML parsing (just enough for the editor's own markup)
// ---------------------------------------------------------------------------------------

#[derive(Debug)]
enum Node {
    Text(String),
    Element(Element),
}

#[derive(Debug)]
struct Element {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

impl Element {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn attr_is(&self, key: &str, value: &str) -> bool {
        self.attr(key).is_some_and(|v| v.eq_ignore_ascii_case(value))
    }

    /// A `<span data-type="copyable" data-secret="true">`: a value drawn as dots in the editor.
    fn is_secret_value(&self) -> bool {
        self.name == "span" && self.attr_is("data-type", "copyable") && self.attr_is("data-secret", "true")
    }
}

const VOID_ELEMENTS: &[&str] = &[
    "br", "hr", "img", "input", "meta", "link", "wbr", "col", "area", "base", "embed", "source",
    "track", "param",
];

fn push_text(stack: &mut [Element], text: &str) {
    if text.is_empty() {
        return;
    }
    let decoded = decode_html_entities(text);
    let Some(parent) = stack.last_mut() else {
        return;
    };
    if let Some(Node::Text(prev)) = parent.children.last_mut() {
        prev.push_str(&decoded);
    } else {
        parent.children.push(Node::Text(decoded.into_owned()));
    }
}

fn parse_attrs(src: &str) -> Vec<(String, String)> {
    let b = src.as_bytes();
    let n = b.len();
    let mut attrs = Vec::new();
    let mut i = 0;
    while i < n {
        while i < n && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        while i < n && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = src[start..i].to_ascii_lowercase();
        while i < n && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < n && b[i] == b'=' {
            i += 1;
            while i < n && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < n && (b[i] == b'"' || b[i] == b'\'') {
                let quote = b[i];
                i += 1;
                let vstart = i;
                while i < n && b[i] != quote {
                    i += 1;
                }
                value = decode_html_entities(&src[vstart..i]).into_owned();
                i += 1;
            } else {
                let vstart = i;
                while i < n && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = decode_html_entities(&src[vstart..i]).into_owned();
            }
        }
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

fn close_into_parent(stack: &mut Vec<Element>) {
    if stack.len() > 1 {
        let el = stack.pop().expect("stack has a parent");
        if let Some(parent) = stack.last_mut() {
            parent.children.push(Node::Element(el));
        }
    }
}

fn parse_html(html: &str) -> Vec<Node> {
    let mut stack = vec![Element {
        name: "#root".to_string(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];
    let b = html.as_bytes();
    let n = b.len();
    let mut i = 0;

    while i < n {
        let lt = html[i..].find('<').map_or(n, |p| p + i);
        push_text(&mut stack, &html[i..lt]);
        if lt >= n {
            break;
        }
        if html[lt..].starts_with("<!--") {
            i = html[lt + 4..].find("-->").map_or(n, |p| lt + 4 + p + 3);
            continue;
        }
        // A `<` that does not start a tag is text
        let next = b.get(lt + 1).copied().unwrap_or(b' ');
        if !(next.is_ascii_alphabetic() || next == b'/' || next == b'!' || next == b'?') {
            push_text(&mut stack, "<");
            i = lt + 1;
            continue;
        }
        let mut j = lt + 1;
        let mut quote: Option<u8> = None;
        while j < n {
            let ch = b[j];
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
        if j >= n {
            break;
        }
        let raw = &html[lt + 1..j];
        i = j + 1;
        if raw.starts_with('!') || raw.starts_with('?') {
            continue;
        }
        let closing = raw.starts_with('/');
        let body = if closing { &raw[1..] } else { raw };
        let name_len = body.bytes().take_while(|c| c.is_ascii_alphanumeric()).count();
        if name_len == 0 {
            continue;
        }
        let name = body[..name_len].to_ascii_lowercase();
        if closing {
            if let Some(pos) = stack.iter().rposition(|el| el.name == name) {
                if pos > 0 {
                    while stack.len() > pos {
                        close_into_parent(&mut stack);
                    }
                }
            }
            continue;
        }
        let attr_src = &body[name_len..];
        let self_closing = attr_src.trim_end().ends_with('/');
        let el = Element {
            name: name.clone(),
            attrs: parse_attrs(attr_src),
            children: Vec::new(),
        };
        if self_closing || VOID_ELEMENTS.contains(&name.as_str()) {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(Node::Element(el));
            }
        } else {
            stack.push(el);
        }
    }
    while stack.len() > 1 {
        close_into_parent(&mut stack);
    }
    stack.pop().map(|root| root.children).unwrap_or_default()
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// HTML -> plain text (the editor's getText({ blockSeparator: "\n" }))
// ---------------------------------------------------------------------------------------

fn is_editor_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "li" | "blockquote" | "pre" | "hr" | "img"
    )
}

fn is_text_container(name: &str) -> bool {
    !matches!(
        name,
        "#root" | "ul" | "ol" | "li" | "blockquote" | "div" | "table" | "thead" | "tbody" | "tr"
    )
}

fn plain_walk(nodes: &[Node], parent: &str, in_pre: bool, first: &mut bool, out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => {
                if in_pre {
                    out.push_str(text);
                } else if !text.trim().is_empty() || is_text_container(parent) {
                    out.push_str(&collapse_whitespace(text));
                }
            }
            Node::Element(el) => {
                let name = el.name.as_str();
                if name == "label" || name == "input" {
                    continue;
                }
                if name == "br" {
                    out.push('\n');
                    continue;
                }
                // Plain text is searched and shown in previews, so a secret value is masked
                if el.is_secret_value() {
                    out.push_str(SECRET_MASK);
                    continue;
                }
                if is_editor_block(name) {
                    if !*first {
                        out.push('\n');
                    }
                    *first = false;
                }
                plain_walk(&el.children, name, in_pre || name == "pre", first, out);
            }
        }
    }
}

/// The plain text the editor stores beside a note's HTML: every block after the first
/// starts on a new line, line breaks are kept and checkbox labels are left out.
pub fn plain_text_from_html(html: &str) -> String {
    let nodes = parse_html(html);
    let mut out = String::new();
    let mut first = true;
    plain_walk(&nodes, "#root", false, &mut first, &mut out);
    out
}

// ---------------------------------------------------------------------------------------
// HTML -> Markdown
// ---------------------------------------------------------------------------------------

struct MdBlock {
    text: String,
    is_list: bool,
}

/// What becomes of a secret value (`<span data-type="copyable" data-secret="true">`) in Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretMode<'a> {
    /// The value is written as it is: only for a Markdown round trip that stays on this computer.
    #[allow(dead_code)]
    Keep,
    /// The value is replaced by the mask: for anything that is read outside the editor.
    Mask,
    /// The value is masked and named with a `data-ref` for the tab `scope` (see
    /// [`secret_ref`]), so content written back to that tab with the same span gets the value
    /// back through [`restore_secret_refs`].
    Ref { scope: &'a str },
}

/// Swaps each secret value's content for the mask, naming each with its `data-ref` for the
/// tab `scope` when one is given.
fn mask_secret_values(nodes: &mut [Node], scope: Option<&str>) {
    for node in nodes {
        if let Node::Element(el) = node {
            if el.is_secret_value() {
                let mut inner = String::new();
                write_html(&el.children, &mut inner);
                el.children = vec![Node::Text(SECRET_MASK.to_string())];
                el.attrs.retain(|(k, _)| k != "data-ref");
                if let Some(scope) = scope {
                    el.attrs.push(("data-ref".to_string(), secret_ref(scope, &inner)));
                }
            } else {
                mask_secret_values(&mut el.children, scope);
            }
        }
    }
}

/// Writes parsed nodes back as HTML: a secret value's content, line breaks and marks kept.
fn write_html(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(&escape_html(text)),
            Node::Element(el) => {
                out.push('<');
                out.push_str(&el.name);
                for (key, value) in &el.attrs {
                    out.push(' ');
                    out.push_str(key);
                    out.push_str("=\"");
                    out.push_str(&escape_html(value));
                    out.push('"');
                }
                out.push('>');
                if !VOID_ELEMENTS.contains(&el.name.as_str()) {
                    write_html(&el.children, out);
                    out.push_str("</");
                    out.push_str(&el.name);
                    out.push('>');
                }
            }
        }
    }
}

/// The inner HTML of each secret value, in order.
fn collect_secret_values(nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        if let Node::Element(el) = node {
            if el.is_secret_value() {
                let mut inner = String::new();
                write_html(&el.children, &mut inner);
                out.push(inner);
            } else {
                collect_secret_values(&el.children, out);
            }
        }
    }
}

/// Where the `</span>` that closes a span opened just before `s` starts in `s`.
fn matching_span_close(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = 0;
    loop {
        let close = i + s[i..].find("</span>")?;
        depth += s[i..close].matches("<span").count();
        depth -= 1;
        if depth == 0 {
            return Some(close);
        }
        i = close + "</span>".len();
    }
}

/// Puts the values back into the secret values of `new_html` that carry the `data-ref` get_note
/// gave them (see [`SecretMode::Ref`]), taking them from `old_html`, the content of the tab
/// `scope` being written. A value comes back whole, with its line breaks and marks.
/// Nothing is saved when a value would be lost or made up: a ref with no value behind it, or
/// a secret value written back as the mask without its ref.
pub fn restore_secret_refs(new_html: &str, old_html: &str, scope: &str) -> Result<String, String> {
    let dots = format!("{SECRET_OPEN_PREFIX}>{SECRET_MASK}</span>");
    if new_html.contains(&dots) {
        return Err(format!(
            "Nothing was changed: a secret value was written as {SECRET_MASK} without the data-ref get_note gave it, so its value would be lost. Write each secret value's span back exactly as get_note gave it, data-ref included."
        ));
    }
    let prefix = format!("{SECRET_OPEN_PREFIX} data-ref=\"");
    if !new_html.contains(&prefix) {
        return Ok(new_html.to_string());
    }
    let mut values = Vec::new();
    collect_secret_values(&parse_html(old_html), &mut values);

    let mut out = String::with_capacity(new_html.len());
    let mut rest = new_html;
    while let Some(at) = rest.find(&prefix) {
        out.push_str(&rest[..at]);
        let after = &rest[at + prefix.len()..];
        let end = after.find("\">").ok_or("A secret value's tag is cut off.")?;
        let r = &after[..end];
        let value = values.iter().find(|v| secret_ref(scope, v) == r).ok_or_else(|| {
            format!(
                "Nothing was changed: this tab has no secret value with data-ref \"{r}\". It was changed since you read it, it belongs to another tab, or Stash restarted since: read the tab again with get_note and keep each secret value's span exactly as it gave it."
            )
        })?;
        let inner = &after[end + 2..];
        let close = matching_span_close(inner).ok_or("A secret value's tag is not closed.")?;
        out.push_str(SECRET_OPEN_PREFIX);
        out.push('>');
        out.push_str(value);
        out.push_str("</span>");
        rest = &inner[close + "</span>".len()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Converts a note's stored HTML to Markdown, with secret values masked.
pub fn html_to_markdown(html: &str) -> String {
    html_to_markdown_with(html, SecretMode::Mask)
}

/// Converts a note's stored HTML to Markdown, treating secret values as `mode` says.
pub fn html_to_markdown_with(html: &str, mode: SecretMode) -> String {
    let mut nodes = parse_html(html);
    match mode {
        SecretMode::Keep => {}
        SecretMode::Mask => mask_secret_values(&mut nodes, None),
        SecretMode::Ref { scope } => mask_secret_values(&mut nodes, Some(scope)),
    }
    let blocks = md_blocks(&nodes);
    blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn is_md_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "li" | "blockquote" | "pre" | "hr"
            | "div" | "table" | "thead" | "tbody" | "tr" | "td" | "th" | "section" | "article"
            | "header" | "footer" | "figure"
    )
}

fn md_blocks(nodes: &[Node]) -> Vec<MdBlock> {
    let mut out = Vec::new();
    let mut run: Vec<&Node> = Vec::new();
    for node in nodes {
        match node {
            Node::Element(el) if is_md_block(&el.name) => {
                flush_inline_run(&mut run, &mut out);
                md_block(el, &mut out);
            }
            _ => run.push(node),
        }
    }
    flush_inline_run(&mut run, &mut out);
    out
}

fn flush_inline_run(run: &mut Vec<&Node>, out: &mut Vec<MdBlock>) {
    if run.is_empty() {
        return;
    }
    let mut text = String::new();
    for node in run.drain(..) {
        md_inline(node, &mut text);
    }
    let text = trim_lines(&text);
    if !text.is_empty() {
        out.push(MdBlock {
            text: escape_line_starts(&text),
            is_list: false,
        });
    }
}

fn trim_lines(text: &str) -> String {
    text.split('\n')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches('\n')
        .to_string()
}

fn md_block(el: &Element, out: &mut Vec<MdBlock>) {
    let name = el.name.as_str();
    match name {
        "p" => {
            let text = trim_lines(&md_inline_children(&el.children));
            if !text.is_empty() {
                out.push(MdBlock {
                    text: escape_line_starts(&text),
                    is_list: false,
                });
            }
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level: usize = name[1..].parse().unwrap_or(1);
            let text = md_inline_children(&el.children)
                .replace('\n', " ")
                .trim()
                .to_string();
            if !text.is_empty() {
                out.push(MdBlock {
                    text: format!("{} {}", "#".repeat(level), text),
                    is_list: false,
                });
            }
        }
        "ul" | "ol" => {
            let text = md_list(el);
            if !text.is_empty() {
                out.push(MdBlock { text, is_list: true });
            }
        }
        "li" => {
            let text = md_list_item(el, "- ".to_string(), 2);
            out.push(MdBlock { text, is_list: true });
        }
        "blockquote" => {
            let inner = md_blocks(&el.children)
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            if !inner.is_empty() {
                let quoted = inner
                    .split('\n')
                    .map(|line| if line.is_empty() { ">".to_string() } else { format!("> {line}") })
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(MdBlock {
                    text: quoted,
                    is_list: false,
                });
            }
        }
        "pre" => out.push(MdBlock {
            text: md_code_block(el),
            is_list: false,
        }),
        "hr" => out.push(MdBlock {
            text: "---".to_string(),
            is_list: false,
        }),
        _ => out.extend(md_blocks(&el.children)),
    }
}

fn md_list(el: &Element) -> String {
    let ordered = el.name == "ol";
    let mut number: u64 = el
        .attr("start")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(1);
    let mut items = Vec::new();
    for child in &el.children {
        let Node::Element(li) = child else {
            continue;
        };
        if li.name != "li" {
            // A list nested straight inside a list: keep it under the previous item
            let nested = md_blocks(std::slice::from_ref(child));
            for block in nested {
                items.push(indent_lines(&block.text, 2, true));
            }
            continue;
        }
        let (marker, indent) = if li.attr_is("data-type", "taskItem") {
            let checked = li.attr_is("data-checked", "true");
            ((if checked { "- [x] " } else { "- [ ] " }).to_string(), 2)
        } else if ordered {
            let m = format!("{number}. ");
            let len = m.len();
            (m, len)
        } else {
            ("- ".to_string(), 2)
        };
        number += 1;
        items.push(md_list_item(li, marker, indent));
    }
    items.join("\n")
}

fn md_list_item(li: &Element, marker: String, indent: usize) -> String {
    let is_task = li.attr_is("data-type", "taskItem");
    let mut children: Vec<&Node> = Vec::new();
    for child in &li.children {
        match child {
            // The checkbox of a task item is drawn by the editor, its text sits in a div
            Node::Element(el) if is_task && (el.name == "label" || el.name == "input") => {}
            Node::Element(el) if is_task && el.name == "div" => children.extend(el.children.iter()),
            _ => children.push(child),
        }
    }
    let blocks = md_blocks_refs(&children);
    let mut body = String::new();
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            body.push_str(if block.is_list { "\n" } else { "\n\n" });
        }
        body.push_str(&block.text);
    }
    let body = indent_lines(&body, indent, false);
    format!("{marker}{body}").trim_end().to_string()
}

fn md_blocks_refs(nodes: &[&Node]) -> Vec<MdBlock> {
    let mut out = Vec::new();
    let mut run: Vec<&Node> = Vec::new();
    for node in nodes {
        match node {
            Node::Element(el) if is_md_block(&el.name) => {
                flush_inline_run(&mut run, &mut out);
                md_block(el, &mut out);
            }
            _ => run.push(*node),
        }
    }
    flush_inline_run(&mut run, &mut out);
    out
}

/// Indents every line but the first (or every line, with `all`); empty lines stay empty.
fn indent_lines(text: &str, indent: usize, all: bool) -> String {
    let pad = " ".repeat(indent);
    text.split('\n')
        .enumerate()
        .map(|(idx, line)| {
            if line.is_empty() || (idx == 0 && !all) {
                line.to_string()
            } else {
                format!("{pad}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn raw_text(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Element(el) if el.name == "br" => out.push('\n'),
            Node::Element(el) => raw_text(&el.children, out),
        }
    }
}

fn md_code_block(pre: &Element) -> String {
    let lang = pre
        .children
        .iter()
        .find_map(|child| match child {
            Node::Element(el) if el.name == "code" => el.attr("class"),
            _ => None,
        })
        .and_then(|class| {
            class
                .split_whitespace()
                .find_map(|c| c.strip_prefix("language-"))
        })
        .unwrap_or("")
        .to_string();
    let mut text = String::new();
    raw_text(&pre.children, &mut text);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    let longest = longest_run(text, '`');
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}{lang}\n{text}\n{fence}")
}

fn longest_run(text: &str, ch: char) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for c in text.chars() {
        if c == ch {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

fn md_inline_children(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        md_inline(node, &mut out);
    }
    out
}

fn escape_md_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (idx, &ch) in chars.iter().enumerate() {
        let prev = if idx > 0 { Some(chars[idx - 1]) } else { None };
        let next = chars.get(idx + 1).copied();
        let escape = match ch {
            '\\' | '`' | '[' => true,
            // A star between spaces (2 * 3) cannot open or close emphasis. At either end of
            // this text the neighbour is unknown (a line start, or formatted text next to it),
            // so the star is escaped there.
            '*' => !(prev.is_some_and(char::is_whitespace) && next.is_some_and(char::is_whitespace)),
            '_' => !prev.is_some_and(|p| p.is_alphanumeric()),
            '~' | '=' => next.map_or(true, |n| n == ch) || prev.map_or(true, |p| p == ch),
            '<' => next.map_or(true, |n| n.is_ascii_alphabetic() || n == '/'),
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Keeps a line of text from reading as a heading, list, quote, fence or rule.
fn escape_line_starts(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0
                && matches!(line.as_bytes().get(digits), Some(b'.') | Some(b')'))
                && matches!(line.as_bytes().get(digits + 1), None | Some(b' '))
            {
                return format!("{}\\{}", &line[..digits], &line[digits..]);
            }
            let needs = line.starts_with('#')
                || line.starts_with('>')
                || line.starts_with("- ")
                || line.starts_with("+ ")
                || line.starts_with("* ")
                || line == "-"
                || line == "+"
                || line == "*"
                || line.starts_with("```")
                || line.starts_with("~~~")
                || is_rule(line)
                || setext_level(line).is_some();
            if needs {
                format!("\\{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Wraps inline Markdown in a delimiter, keeping surrounding spaces outside of it.
fn wrap_inline(inner: &str, delim: &str, out: &mut String) {
    let start_trimmed = inner.trim_start();
    let leading = &inner[..inner.len() - start_trimmed.len()];
    let core = start_trimmed.trim_end();
    let trailing = &start_trimmed[core.len()..];
    if core.is_empty() {
        out.push_str(inner);
        return;
    }
    out.push_str(leading);
    out.push_str(delim);
    out.push_str(core);
    out.push_str(delim);
    out.push_str(trailing);
}

/// Wraps inline Markdown in an HTML mark (`<u>` and the colored ones).
fn wrap_tag(inner: &str, open: &str, close: &str, out: &mut String) {
    if inner.is_empty() {
        return;
    }
    out.push_str(open);
    out.push_str(inner);
    out.push_str(close);
}

fn md_destination(url: &str) -> String {
    if url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

fn md_inline(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(&escape_md_text(&collapse_whitespace(text))),
        Node::Element(el) => match el.name.as_str() {
            "br" => out.push('\n'),
            "strong" | "b" => wrap_inline(&md_inline_children(&el.children), "**", out),
            "em" | "i" => wrap_inline(&md_inline_children(&el.children), "*", out),
            "s" | "strike" | "del" => wrap_inline(&md_inline_children(&el.children), "~~", out),
            "u" => wrap_tag(&md_inline_children(&el.children), "<u>", "</u>", out),
            "mark" => {
                let inner = md_inline_children(&el.children);
                let color = el
                    .attr("data-color")
                    .and_then(safe_css_color)
                    .or_else(|| el.attr("style").and_then(|s| style_value(s, "background-color")));
                match color {
                    Some(color) => {
                        wrap_tag(&inner, &format!("<mark data-color=\"{color}\">"), "</mark>", out)
                    }
                    None => wrap_inline(&inner, "==", out),
                }
            }
            "code" => {
                let mut code = String::new();
                raw_text(&el.children, &mut code);
                let code = code.replace('\n', " ");
                if code.is_empty() {
                    return;
                }
                let ticks = "`".repeat(longest_run(&code, '`') + 1);
                let pad = if code.starts_with('`') || code.ends_with('`') { " " } else { "" };
                out.push_str(&format!("{ticks}{pad}{code}{pad}{ticks}"));
            }
            "a" => {
                let label = md_inline_children(&el.children);
                let href = el.attr("href").unwrap_or("").trim();
                if href.is_empty() {
                    out.push_str(&label);
                    return;
                }
                let plain_label = label.replace('\\', "");
                if plain_label.trim() == href && !href.contains([' ', '<', '>']) {
                    out.push_str(&format!("<{href}>"));
                } else {
                    let label = if label.trim().is_empty() { href.to_string() } else { label };
                    out.push_str(&format!("[{}]({})", label, md_destination(href)));
                }
            }
            "img" => {
                let src = el.attr("src").unwrap_or("");
                if src.is_empty() {
                    return;
                }
                let alt = el.attr("alt").unwrap_or("");
                let dest = if src.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")) {
                    image_ref(src)
                } else {
                    md_destination(src)
                };
                out.push_str(&format!("![{}]({})", escape_md_text(alt), dest));
            }
            "span" if el.attr_is("data-type", "file-chip") => {
                let path = el.attr("path").or_else(|| el.attr("data-path")).unwrap_or("");
                if path.is_empty() {
                    return;
                }
                let is_dir = el.attr_is("isdir", "true");
                let mut name = el.attr("name").unwrap_or("").to_string();
                if name.is_empty() {
                    name = md_inline_children(&el.children);
                }
                if name.trim().is_empty() {
                    name = file_name_of(path).to_string();
                }
                let sep = if is_dir && !path.ends_with(['\\', '/']) { "\\" } else { "" };
                out.push_str(&format!(
                    "[{}](<file:///{}{}>)",
                    escape_md_text(&name),
                    path.replace('<', "%3C").replace('>', "%3E"),
                    sep
                ));
            }
            "span" if el.attr_is("data-type", "copyable") => {
                let inner = md_inline_children(&el.children);
                let open = if el.attr_is("data-secret", "true") {
                    match el.attr("data-ref").filter(|r| is_secret_ref(r)) {
                        Some(r) => format!("{SECRET_OPEN_PREFIX} data-ref=\"{r}\">"),
                        None => format!("{SECRET_OPEN_PREFIX}>"),
                    }
                } else {
                    COPYABLE_OPEN.to_string()
                };
                wrap_tag(&inner, &open, "</span>", out);
            }
            "span" => {
                let inner = md_inline_children(&el.children);
                match el.attr("style").and_then(style_color) {
                    Some(color) => {
                        wrap_tag(&inner, &format!("<span style=\"color: {color}\">"), "</span>", out)
                    }
                    None => out.push_str(&inner),
                }
            }
            "input" | "label" => {}
            _ => {
                for child in &el.children {
                    md_inline(child, out);
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{build_note_preview, count_checklist_progress, PreviewKind};

    #[test]
    fn headings_paragraphs_and_marks_become_editor_html() {
        assert_eq!(
            markdown_to_html("# Plan\n\nShip the **edge** polish."),
            "<h1>Plan</h1><p>Ship the <strong>edge</strong> polish.</p>"
        );
        assert_eq!(
            markdown_to_html("*a* _b_ ~~c~~ ==d== `e < f` ***g***"),
            "<p><em>a</em> <em>b</em> <s>c</s> <mark>d</mark> <code>e &lt; f</code> <em><strong>g</strong></em></p>"
        );
        assert_eq!(markdown_to_html("Title\n==="), "<h1>Title</h1>");
        assert_eq!(markdown_to_html("## Closed ##"), "<h2>Closed</h2>");
    }

    #[test]
    fn underscores_inside_words_and_lone_stars_stay_text() {
        assert_eq!(markdown_to_html("snake_case_name"), "<p>snake_case_name</p>");
        assert_eq!(markdown_to_html("2 * 3 * 4"), "<p>2 * 3 * 4</p>");
        assert_eq!(markdown_to_html(r"\*not em\*"), "<p>*not em*</p>");
    }

    #[test]
    fn single_newlines_are_line_breaks_and_blank_lines_split_paragraphs() {
        assert_eq!(markdown_to_html("a\nb\n\nc"), "<p>a<br>b</p><p>c</p>");
    }

    #[test]
    fn raw_html_is_shown_as_text() {
        assert_eq!(
            markdown_to_html("<script>alert(1)</script> & <b>x</b>"),
            "<p>&lt;script&gt;alert(1)&lt;/script&gt; &amp; &lt;b&gt;x&lt;/b&gt;</p>"
        );
    }

    #[test]
    fn bullet_ordered_and_nested_lists_match_tiptap() {
        assert_eq!(
            markdown_to_html("- a\n  - b\n- c"),
            "<ul><li><p>a</p><ul><li><p>b</p></li></ul></li><li><p>c</p></li></ul>"
        );
        assert_eq!(
            markdown_to_html("3. a\n4. b"),
            "<ol start=\"3\"><li><p>a</p></li><li><p>b</p></li></ol>"
        );
        assert_eq!(markdown_to_html("1. one"), "<ol><li><p>one</p></li></ol>");
        // A paragraph straight before a list, and a list followed by a paragraph
        assert_eq!(
            markdown_to_html("Intro\n- x\n\nAfter"),
            "<p>Intro</p><ul><li><p>x</p></li></ul><p>After</p>"
        );
    }

    #[test]
    fn task_lists_use_tiptap_task_items_and_count_as_checklist() {
        let html = markdown_to_html("- [x] Done\n- [ ] Open");
        assert_eq!(
            html,
            concat!(
                "<ul data-type=\"taskList\">",
                "<li data-checked=\"true\" data-type=\"taskItem\"><label><input type=\"checkbox\" checked=\"checked\"><span></span></label><div><p>Done</p></div></li>",
                "<li data-checked=\"false\" data-type=\"taskItem\"><label><input type=\"checkbox\"><span></span></label><div><p>Open</p></div></li>",
                "</ul>"
            )
        );
        assert_eq!(count_checklist_progress(&html), (1, 2));
        let preview = build_note_preview(&html);
        assert_eq!(preview.len(), 2);
        assert_eq!(
            (preview[0].kind, preview[0].text.as_str(), preview[0].checked),
            (PreviewKind::Task, "Done", true)
        );
        assert_eq!(
            (preview[1].kind, preview[1].text.as_str(), preview[1].checked),
            (PreviewKind::Task, "Open", false)
        );
    }

    #[test]
    fn hub_preview_reads_converted_markdown_like_a_typed_note() {
        let html = markdown_to_html("## Plan\n\nShip it.\n\n- First\n- Second\n\n```ts\nlet a = 1;\n```");
        let preview = build_note_preview(&html);
        let kinds: Vec<_> = preview.iter().map(|l| (l.kind, l.text.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (PreviewKind::Heading, "Plan"),
                (PreviewKind::Text, "Ship it."),
                (PreviewKind::Bullet, "First"),
                (PreviewKind::Bullet, "Second"),
                (PreviewKind::Code, "let a = 1;"),
            ]
        );
    }

    #[test]
    fn code_blocks_keep_their_text_and_language() {
        assert_eq!(
            markdown_to_html("```ts\nif (a < b) {\n  x();\n}\n```"),
            "<pre><code class=\"language-ts\">if (a &lt; b) {\n  x();\n}</code></pre>"
        );
        assert_eq!(markdown_to_html("~~~\nplain\n~~~"), "<pre><code>plain</code></pre>");
        // An unclosed fence runs to the end
        assert_eq!(markdown_to_html("```\n# not a heading"), "<pre><code># not a heading</code></pre>");
    }

    #[test]
    fn quotes_and_rules() {
        assert_eq!(
            markdown_to_html("> quoted\n> more\n\n---"),
            "<blockquote><p>quoted<br>more</p></blockquote><hr>"
        );
    }

    #[test]
    fn links_keep_only_safe_targets() {
        assert_eq!(
            markdown_to_html("[docs](https://x.dev/a_b) and <https://y.dev>"),
            format!(
                "<p><a {LINK_ATTRS} href=\"https://x.dev/a_b\">docs</a> and <a {LINK_ATTRS} href=\"https://y.dev\">https://y.dev</a></p>"
            )
        );
        assert_eq!(markdown_to_html("[click](javascript:alert(1))"), "<p>click</p>");
        assert_eq!(
            markdown_to_html("see https://z.dev/page."),
            format!("<p>see <a {LINK_ATTRS} href=\"https://z.dev/page\">https://z.dev/page</a>.</p>")
        );
    }

    #[test]
    fn images_load_only_from_local_attachments() {
        assert_eq!(
            markdown_to_html("![shot](http://asset.localhost/C%3A%5Ca.png)"),
            "<img src=\"http://asset.localhost/C%3A%5Ca.png\" alt=\"shot\">"
        );
        assert_eq!(
            markdown_to_html("![pic](https://tracker.example/p.png)"),
            format!("<p><a {LINK_ATTRS} href=\"https://tracker.example/p.png\">pic</a></p>")
        );
    }

    #[test]
    fn file_links_become_file_chips_only_for_files_the_note_has() {
        let md = "[report.pdf](<file:///C:\\Work Docs\\report.pdf>)";
        // A new file link stays text: assistants must not plant shortcuts to local files
        assert_eq!(markdown_to_html(md), "<p><code>C:\\Work Docs\\report.pdf</code></p>");
        assert_eq!(
            markdown_to_html("[setup](file:///C:/x/setup.msi)"),
            "<p>setup <code>C:\\x\\setup.msi</code></p>"
        );

        let mut assets = NoteAssets::default();
        assets.collect("<p><span path=\"C:\\Work Docs\\report.pdf\" name=\"report.pdf\" isdir=\"false\" data-type=\"file-chip\"></span></p>");
        let html = markdown_to_html_in_note(md, &assets);
        assert_eq!(
            html,
            "<p><span path=\"C:\\Work Docs\\report.pdf\" name=\"report.pdf\" isdir=\"false\" data-type=\"file-chip\"></span></p>"
        );
        assert_eq!(html_to_markdown(&html), "[report.pdf](<file:///C:\\Work Docs\\report.pdf>)");
        // Network paths are refused
        assert_eq!(
            markdown_to_html_in_note("[x](file://server/share/a.txt)", &assets),
            "<p>x</p>"
        );
        // The note's files are only known during that one conversion
        assert_eq!(markdown_to_html(md), "<p><code>C:\\Work Docs\\report.pdf</code></p>");
    }

    #[test]
    fn pictures_inside_the_note_read_as_short_references_and_come_back() {
        let data = "data:image/png;base64,iVBORw0KGgo=";
        let html = format!("<p>a</p><img src=\"{data}\"><img src=\"https://cdn.example/p.png\" alt=\"web\">");
        let md = html_to_markdown(&html);
        let reference = image_ref(data);
        assert_eq!(md, format!("a\n\n![]({reference})![web](https://cdn.example/p.png)"));

        let mut assets = NoteAssets::default();
        assets.collect(&html);
        let back = markdown_to_html_in_note(&md, &assets);
        assert!(back.contains(&format!("<img src=\"{data}\">")), "{back}");
        assert!(back.contains("<img src=\"https://cdn.example/p.png\" alt=\"web\">"), "{back}");

        // Outside that note the reference resolves to nothing and the web picture to a link
        let elsewhere = markdown_to_html(&md);
        assert!(!elsewhere.contains("<img"), "{elsewhere}");
        // A picture written as data loads nothing, so it is kept; other data is not
        assert_eq!(markdown_to_html(&format!("![]({data})")), format!("<img src=\"{data}\">"));
        assert_eq!(markdown_to_html("![x](data:text/html;base64,PHA+)"), "<p>x</p>");
    }

    #[test]
    fn underline_and_colors_survive_a_round_trip() {
        let html = concat!(
            "<p><u>under</u> <span style=\"color: #ff0000\">red</span> ",
            "<mark data-color=\"rgba(74, 222, 128, 0.34)\" style=\"background-color: rgba(74, 222, 128, 0.34); color: inherit\">green</mark> ",
            "<mark>plain</mark></p>"
        );
        let md = html_to_markdown(html);
        assert_eq!(
            md,
            "<u>under</u> <span style=\"color: #ff0000\">red</span> <mark data-color=\"rgba(74, 222, 128, 0.34)\">green</mark> ==plain=="
        );
        assert_eq!(markdown_to_html(&md), html);
        assert_eq!(html_to_markdown(&markdown_to_html(&md)), md);

        // Nested marks and Markdown inside them
        assert_eq!(
            markdown_to_html("<u>a <u>b</u> **c**</u>"),
            "<p><u>a <u>b</u> <strong>c</strong></u></p>"
        );
        // Only the color is rebuilt from a style; anything else in it is dropped
        assert_eq!(
            markdown_to_html("<span style=\"color: red; background: url(x)\">x</span>"),
            "<p><span style=\"color: red\">x</span></p>"
        );
        // Anything else stays text: unsafe colors, other attributes, unclosed tags
        assert_eq!(
            markdown_to_html("<span style=\"color: url(x)\">x</span>"),
            "<p>&lt;span style=&quot;color: url(x)&quot;&gt;x&lt;/span&gt;</p>"
        );
        assert_eq!(
            markdown_to_html("<u class=\"x\">y</u>"),
            "<p>&lt;u class=&quot;x&quot;&gt;y&lt;/u&gt;</p>"
        );
        assert_eq!(markdown_to_html("<u>open"), "<p>&lt;u&gt;open</p>");
        // Literal tags in text are escaped on the way out
        assert_eq!(html_to_markdown("<p>&lt;u&gt;x&lt;/u&gt;</p>"), "\\<u>x\\</u>");
    }

    #[test]
    fn stars_next_to_formatting_or_at_line_starts_stay_text() {
        for html in [
            "<p>* not a list</p>",
            "<p>a*<strong>b</strong></p>",
            "<p>x<br>* y</p>",
            "<p><em>a</em>*</p>",
            "<p>a~<s>b</s>~</p>",
            "<p>=<mark>b</mark></p>",
        ] {
            let md = html_to_markdown(html);
            assert_eq!(markdown_to_html(&md), html, "{md}");
        }
    }

    #[test]
    fn editor_html_reads_back_as_markdown() {
        let html = concat!(
            "<h2>Plan</h2><p>Ship the <strong>edge </strong>polish<br>today</p>",
            "<ul><li><p>First</p><ul><li><p>Nested</p></li></ul></li><li><p>Second</p></li></ul>",
            "<ol start=\"2\"><li><p>two</p></li></ol>",
            "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked=\"checked\"><span></span></label><div><p>Done</p></div></li></ul>",
            "<pre><code class=\"language-rust\">fn main() {}\n</code></pre>",
            "<blockquote><p>Quote</p></blockquote><hr><p>a &amp; b &lt; c</p>"
        );
        assert_eq!(
            html_to_markdown(html),
            concat!(
                "## Plan\n\n",
                "Ship the **edge** polish\ntoday\n\n",
                "- First\n  - Nested\n- Second\n\n",
                "2. two\n\n",
                "- [x] Done\n\n",
                "```rust\nfn main() {}\n```\n\n",
                "> Quote\n\n",
                "---\n\n",
                "a & b < c"
            )
        );
    }

    #[test]
    fn markdown_survives_a_round_trip_through_the_editor_html() {
        let md = concat!(
            "# Title\n\n",
            "Text with **bold**, *em*, ~~gone~~, ==marked== and `code`.\n",
            "Second line\n\n",
            "- one\n  - nested\n- two\n\n",
            "- [ ] todo\n- [x] done\n\n",
            "3. three\n4. four\n\n",
            "```js\nconst a = `x`;\n```\n\n",
            "> quoted\n\n",
            "---\n\n",
            "[site](https://example.com) <https://example.org>\n\n",
            "snake_case and 1 * 2"
        );
        let html = markdown_to_html(md);
        assert_eq!(html_to_markdown(&html), md);
        // And the HTML is stable through another pass
        assert_eq!(markdown_to_html(&html_to_markdown(&html)), html);
    }

    #[test]
    fn text_that_looks_like_markdown_is_escaped_on_the_way_out() {
        let html = "<p># not heading</p><p>- not list</p><p>1. not ordered</p><p>a *b* [c]</p>";
        let md = html_to_markdown(html);
        assert_eq!(md, "\\# not heading\n\n\\- not list\n\n1\\. not ordered\n\na \\*b\\* \\[c]");
        assert_eq!(markdown_to_html(&md), html);
    }

    #[test]
    fn plain_text_matches_the_editor_get_text() {
        assert_eq!(plain_text_from_html("<p>a</p><p>b<br>c</p>"), "a\nb\nc");
        assert_eq!(plain_text_from_html(""), "");
        // Every block after the first starts a line; checkbox labels add nothing
        let tasks = markdown_to_html("# T\n\n- [x] a");
        assert_eq!(plain_text_from_html(&tasks), "T\n\n\na");
        assert_eq!(
            plain_text_from_html("<pre><code>x\n  y</code></pre><p>a &amp; b</p>"),
            "x\n  y\na & b"
        );
    }

    #[test]
    fn broken_or_foreign_html_still_reads() {
        assert_eq!(html_to_markdown("just text"), "just text");
        assert_eq!(html_to_markdown("<p>unclosed <strong>bold"), "unclosed **bold**");
        assert_eq!(html_to_markdown("<div><span>a</span> <i>b</i></div>"), "a *b*");
        assert_eq!(html_to_markdown("<p>x <!-- note --> y</p>"), "x y");
    }

    #[test]
    fn copyable_values_survive_a_round_trip_on_this_computer() {
        let html = concat!(
            "<p>Wi-Fi: <span data-type=\"copyable\">EvAgi5G</span> ",
            "<span data-type=\"copyable\" data-secret=\"true\">hunter2</span></p>"
        );
        let md = html_to_markdown_with(html, SecretMode::Keep);
        assert_eq!(
            md,
            "Wi-Fi: <span data-type=\"copyable\">EvAgi5G</span> <span data-type=\"copyable\" data-secret=\"true\">hunter2</span>"
        );
        assert_eq!(markdown_to_html(&md), html);
    }

    #[test]
    fn secret_values_are_masked_outside_the_editor() {
        let html = "<p>Pin <span data-type=\"copyable\" data-secret=\"true\">1234</span> <span data-type=\"copyable\">open</span></p>";
        let md = html_to_markdown(html);
        assert_eq!(
            md,
            format!("Pin <span data-type=\"copyable\" data-secret=\"true\">{SECRET_MASK}</span> <span data-type=\"copyable\">open</span>")
        );
        assert_eq!(plain_text_from_html(html), format!("Pin {SECRET_MASK} open"));

        // A secret value with marks inside is masked whole, everywhere
        let marked = "<p><span data-type=\"copyable\" data-secret=\"true\">12<strong>34</strong></span></p>";
        assert!(!html_to_markdown(marked).contains("34"));
        assert_eq!(plain_text_from_html(marked), SECRET_MASK);
        assert_eq!(build_note_preview(marked)[0].text, SECRET_MASK);

        // A number already in the stored HTML is not passed on
        let stored = "<p><span data-type=\"copyable\" data-secret=\"true\" data-ref=\"7\">x</span></p>";
        assert!(!html_to_markdown(stored).contains("data-ref"));
    }

    #[test]
    fn secret_values_read_with_a_ref_get_their_values_back() {
        const TAB: &str = "note-1/tab-1";
        let read = |html: &str| html_to_markdown_with(html, SecretMode::Ref { scope: TAB });
        let back = |md: &str, old: &str| restore_secret_refs(&markdown_to_html(md), old, TAB);
        let old = concat!(
            "<p><span data-type=\"copyable\" data-secret=\"true\">first&amp;1</span> and ",
            "<span data-type=\"copyable\" data-secret=\"true\">second</span></p>"
        );
        let md = read(old);
        assert!(!md.contains("first") && !md.contains("second"));
        // A ref names a value's inner HTML in its tab
        let (first, second) = (secret_ref(TAB, "first&amp;1"), secret_ref(TAB, "second"));
        assert_ne!(first, second);
        assert!(md.contains(&format!("data-ref=\"{first}\"")));
        assert!(md.contains(&format!("data-ref=\"{second}\"")));

        // The text around them is rewritten; the values come back from the old content
        let edited = md.replace(" and ", " then ");
        let expected = concat!(
            "<p><span data-type=\"copyable\" data-secret=\"true\">first&amp;1</span> then ",
            "<span data-type=\"copyable\" data-secret=\"true\">second</span></p>"
        );
        assert_eq!(back(&edited, old).unwrap(), expected);

        // A secret added above them since they were read does not shift them
        let now = format!("<p><span data-type=\"copyable\" data-secret=\"true\">pin</span></p>{old}");
        assert_eq!(back(&edited, &now).unwrap(), expected);

        // The same password in another tab gets another ref, and a ref read there is refused here
        let other = html_to_markdown_with(old, SecretMode::Ref { scope: "note-2/tab-1" });
        assert!(!other.contains(&first));
        assert!(back(&other, old).is_err());

        // A ref with no value behind it (changed since, made up) is refused
        let forged = format!(
            "<span data-type=\"copyable\" data-secret=\"true\" data-ref=\"{}\">{SECRET_MASK}</span>",
            secret_ref(TAB, "third")
        );
        assert!(back(&forged, old).is_err());

        // Dots written back without their ref would replace the value: refused, also for the
        // masked Markdown copy
        let dropped = md.replace(&format!(" data-ref=\"{first}\""), "");
        assert!(back(&dropped, old).is_err());
        assert!(back(&html_to_markdown(old), old).is_err());

        // A secret written without a ref is a new value, kept as written
        let fresh = "<span data-type=\"copyable\" data-secret=\"true\">new</span>";
        assert_eq!(back(fresh, old).unwrap(), format!("<p>{fresh}</p>"));

        // Only a ref secret_ref can make is read as a tag
        for odd in ["x", "7", "ABCDEF0123456789"] {
            let md = format!("<span data-type=\"copyable\" data-secret=\"true\" data-ref=\"{odd}\">a</span>");
            assert!(!markdown_to_html(&md).contains("<span"), "{odd}");
        }
    }

    #[test]
    fn a_secret_value_comes_back_with_its_line_breaks_and_marks() {
        const TAB: &str = "note-1/tab-1";
        let old = "<p>Code <span data-type=\"copyable\" data-secret=\"true\">line1<br>li<strong>ne2</strong></span></p>";
        let md = html_to_markdown_with(old, SecretMode::Ref { scope: TAB });
        assert!(!md.contains("line1"));
        let edited = md.replace("Code", "Recovery code");
        assert_eq!(
            restore_secret_refs(&markdown_to_html(&edited), old, TAB).unwrap(),
            "<p>Recovery code <span data-type=\"copyable\" data-secret=\"true\">line1<br>li<strong>ne2</strong></span></p>"
        );
    }
}
