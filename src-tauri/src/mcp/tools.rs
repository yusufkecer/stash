//! The MCP tools: their input schemas, safety hints and handlers.
//!
//! Safety rules, all enforced here rather than left to the client:
//! - Deleting is two steps: `trash_note` (restorable) first, `delete_permanently` only for
//!   notes already in the trash.
//! - An automatic backup is taken right before `delete_permanently` (the note alone, in a
//!   `stash-deleted-*` file that is never pruned), `restore_backup` and
//!   `bulk_update_notes`; if it fails, nothing is changed.
//! - A note with unsaved typing in its open window is never changed underneath the user:
//!   the call is refused with a message to try again.
//! - Hidden notes (the "hide" eye in a note) are found by title and tags only, and their
//!   content is left out unless the call asks for it, like the Hub does.
//! - Locked notes keep their text; notes in the trash are restored before they are edited.

use std::collections::HashSet;

use chrono::{DateTime, Local, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use serde_json::{json, Value};

use crate::backups::{self, BackupKind};
use crate::markdown::{html_to_markdown, markdown_to_html_in_note, plain_text_from_html, NoteAssets};
use crate::models::{
    count_checklist_progress, fold_for_match, normalize_iso, utc_now_iso, CreateNoteInput,
    NoteRecord, NoteSummary, NoteTab,
};
use crate::note_ops;
use crate::state::{AppState, MAX_TABS_PER_NOTE};

use super::bridge::{self, BridgeRequest, LinkError};

/// The note colors (themes) of the app.
pub const NOTE_COLORS: &[&str] = &[
    "amber", "sage", "sky", "lavender", "rose", "pearl", "graphite", "midnight",
];
const MAX_MARKDOWN_BYTES: usize = 256 * 1024;
const MAX_BULK_NOTES: usize = 100;
const SNIPPET_CHARS: usize = 200;

/// What the MCP server needs from the running app (nothing, when it is not running).
pub trait AppLink {
    /// Which of these notes have unsaved typing in their open window. `Err` (with the
    /// reason) when Stash is running but could not be asked: then nobody knows.
    fn busy_notes(&self, ids: &[String]) -> Result<Vec<String>, String>;
    /// These notes changed: refresh the Hub and their windows
    fn notes_changed(&self, ids: &[String]);
    /// Opens a note's window; `false` when the app is not running
    fn open_note(&self, id: &str) -> bool;
}

/// Talks to the running app over the local pipe (see `bridge`).
pub struct PipeLink;

impl AppLink for PipeLink {
    fn busy_notes(&self, ids: &[String]) -> Result<Vec<String>, String> {
        match bridge::send(&BridgeRequest::Busy { ids: ids.to_vec() }) {
            Ok(reply) if reply.ok => Ok(reply.busy),
            Ok(reply) => Err(reply.error.unwrap_or_else(|| "Stash refused the request".to_string())),
            Err(LinkError::NotRunning) => Ok(Vec::new()),
            Err(LinkError::Unreachable(why)) => Err(why),
        }
    }

    fn notes_changed(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        if let Err(LinkError::Unreachable(why)) =
            bridge::send(&BridgeRequest::Changed { ids: ids.to_vec() })
        {
            // Goes to the AI client's log: the change is saved, the app just did not hear of it
            eprintln!("stash mcp: Stash did not take the change notice ({why})");
        }
    }

    fn open_note(&self, id: &str) -> bool {
        bridge::send(&BridgeRequest::Open { id: id.to_string() }).is_ok_and(|reply| reply.ok)
    }
}

pub struct Context {
    pub state: AppState,
    pub link: Box<dyn AppLink>,
}

/// A tool's answer: JSON for the client, or a message telling the model what went wrong.
pub type ToolResult = Result<Value, String>;

// ---------------------------------------------------------------------------------------
// Definitions
// ---------------------------------------------------------------------------------------

fn read_only(title: &str) -> Value {
    json!({ "title": title, "readOnlyHint": true, "openWorldHint": false })
}

fn writes(title: &str, idempotent: bool) -> Value {
    json!({
        "title": title,
        "readOnlyHint": false,
        "destructiveHint": false,
        "idempotentHint": idempotent,
        "openWorldHint": false
    })
}

fn destructive(title: &str, idempotent: bool) -> Value {
    json!({
        "title": title,
        "readOnlyHint": false,
        "destructiveHint": true,
        "idempotentHint": idempotent,
        "openWorldHint": false
    })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str], annotations: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        },
        "annotations": annotations
    })
}

fn note_id_prop() -> Value {
    json!({ "type": "string", "description": "The note's id, from search_notes or get_note." })
}

fn tab_prop() -> Value {
    json!({
        "type": "string",
        "description": "Which tab: its id, its 1-based position (\"2\") or its title. Defaults to the tab the note shows."
    })
}

fn color_prop() -> Value {
    json!({ "type": "string", "enum": NOTE_COLORS, "description": "The note's color." })
}

fn tags_prop(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "maxItems": 10, "description": description })
}

pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            "search_notes",
            "Find notes in Stash by text in their title, tags and content (case-insensitive, matches inside words). With no query, lists the most recently changed notes. Returns ids, titles, tags, colors and a short snippet. Notes the user hid in Stash are matched by title and tags only and come without a snippet unless include_hidden_content is true.",
            json!({
                "query": { "type": "string", "description": "Text to look for. Leave out to list recent notes." },
                "section": { "type": "string", "enum": ["active", "archived", "trash", "all"], "description": "Where to look (default: active notes)." },
                "tag": { "type": "string", "description": "Only notes with this tag." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Most notes to return (default 20)." },
                "include_hidden_content": { "type": "boolean", "description": "Also search and show the text of hidden notes. Only when the user asked for it." }
            }),
            &[],
            read_only("Search notes"),
        ),
        tool(
            "get_note",
            "Read a note: its title, tags, color, reminder and every tab's content as Markdown (or one tab). The content of a note the user hid in Stash is left out unless include_hidden_content is true.",
            json!({
                "note_id": note_id_prop(),
                "tab": tab_prop(),
                "include_hidden_content": { "type": "boolean", "description": "Return a hidden note's content. Only when the user asked for this note's content." }
            }),
            &["note_id"],
            read_only("Read a note"),
        ),
        tool(
            "list_tags",
            "List every tag used on notes in Stash.",
            json!({}),
            &[],
            read_only("List tags"),
        ),
        tool(
            "create_note",
            "Create a sticky note in Stash. The content is Markdown: headings, paragraphs, bullet and numbered lists, task lists (- [ ] / - [x]), code blocks, quotes, bold, italic, ~~strike~~, ==highlight==, `code` and links, plus <u>underline</u>, <span style=\"color: #hex\">colored text</span> and <mark data-color=\"#hex\">colored highlight</mark>. Pictures load only from data: URLs; file: links stay text. The note appears in the Hub; no window opens unless open_window is true.",
            json!({
                "title": { "type": "string", "description": "The note's title." },
                "content": { "type": "string", "description": "The note's text, in Markdown." },
                "tags": tags_prop("Tags, without #."),
                "color": color_prop(),
                "open_window": { "type": "boolean", "description": "Also open the note on the desktop (default false)." }
            }),
            &[],
            writes("Create a note", false),
        ),
        tool(
            "update_note",
            "Change a note's title, tags or color, or replace one tab's content with new Markdown (the tab the note shows, unless tab is given). Replacing content overwrites that tab: read it with get_note first and keep what should stay, including its <u>, <span style> and <mark data-color> tags and its stash-image: pictures and file: links, which come back as they were. Refused while the user is typing in the note.",
            json!({
                "note_id": note_id_prop(),
                "title": { "type": "string", "description": "New title." },
                "content": { "type": "string", "description": "New content of the tab, in Markdown. Replaces the tab's content." },
                "tab": tab_prop(),
                "tags": tags_prop("The note's tags (replaces the current ones)."),
                "color": color_prop()
            }),
            &["note_id"],
            writes("Update a note", true),
        ),
        tool(
            "append_to_note",
            "Add Markdown to the end of a note's tab (the tab the note shows, unless tab is given), keeping what is there.",
            json!({
                "note_id": note_id_prop(),
                "content": { "type": "string", "description": "Markdown to add at the end." },
                "tab": tab_prop()
            }),
            &["note_id", "content"],
            writes("Append to a note", false),
        ),
        tool(
            "add_tab",
            &format!("Add a tab (page) to a note, optionally with Markdown content. A note has at most {MAX_TABS_PER_NOTE} tabs."),
            json!({
                "note_id": note_id_prop(),
                "title": { "type": "string", "description": "The tab's title." },
                "content": { "type": "string", "description": "The tab's content, in Markdown." }
            }),
            &["note_id"],
            writes("Add a tab", false),
        ),
        tool(
            "set_reminder",
            "Set or clear a note's reminder; Stash shows a notification at that time. Give an ISO 8601 time with its offset (2026-12-10T09:00:00+03:00), or a time without offset meaning the user's local time (2026-12-10T09:00). null clears the reminder.",
            json!({
                "note_id": note_id_prop(),
                "reminder_at": { "type": ["string", "null"], "description": "When to remind, or null to clear." }
            }),
            &["note_id", "reminder_at"],
            writes("Set a reminder", true),
        ),
        tool(
            "archive_note",
            "Archive a note (it leaves the desktop and the active list, kept in the archive), or bring it back with archived: false.",
            json!({
                "note_id": note_id_prop(),
                "archived": { "type": "boolean", "description": "true to archive (default), false to unarchive." }
            }),
            &["note_id"],
            writes("Archive a note", true),
        ),
        tool(
            "trash_note",
            "Move a note to the trash. It can be brought back with restore_note. This is how to delete a note; delete_permanently only empties it from the trash.",
            json!({ "note_id": note_id_prop() }),
            &["note_id"],
            writes("Move a note to the trash", true),
        ),
        tool(
            "restore_note",
            "Bring a note back from the trash (or the archive) into the active notes.",
            json!({ "note_id": note_id_prop() }),
            &["note_id"],
            writes("Restore a note", true),
        ),
        tool(
            "delete_permanently",
            "Delete a note that is already in the trash, for good. Notes not in the trash are refused: use trash_note first. The note is first saved to a backup of its own that is never pruned, so restore_backup can always bring it back.",
            json!({ "note_id": note_id_prop() }),
            &["note_id"],
            destructive("Delete a note permanently", true),
        ),
        tool(
            "bulk_update_notes",
            &format!("Apply one change to several notes at once (at most {MAX_BULK_NOTES}): archive, unarchive, trash, restore, add_tags, remove_tags or set_color. A backup is taken automatically first. Refused if the user is typing in any of them."),
            json!({
                "note_ids": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MAX_BULK_NOTES, "description": "The notes to change." },
                "action": { "type": "string", "enum": ["archive", "unarchive", "trash", "restore", "add_tags", "remove_tags", "set_color"] },
                "tags": tags_prop("For add_tags and remove_tags."),
                "color": color_prop()
            }),
            &["note_ids", "action"],
            destructive("Change several notes", false),
        ),
        tool(
            "create_backup",
            "Save a backup of all notes (the trash included) now. It is kept apart from the daily automatic backups and never pruned.",
            json!({}),
            &[],
            writes("Back up notes", false),
        ),
        tool(
            "list_backups",
            "List the backups in Stash's backups folder (daily, made on request, safety backups taken before bulk changes and restores, and notes deleted for good), newest first.",
            json!({}),
            &[],
            read_only("List backups"),
        ),
        tool(
            "restore_backup",
            "Bring notes back from a backup (a name from list_backups). Notes missing now are added back; a note is replaced only when the backup's copy is newer than the current one, so newer edits are never lost. A safety backup of the current notes is taken first.",
            json!({ "name": { "type": "string", "description": "The backup's file name, from list_backups." } }),
            &["name"],
            destructive("Restore a backup", false),
        ),
    ]
}

/// Runs a tool; `None` when there is no tool by that name.
pub fn call(ctx: &Context, name: &str, args: &Value) -> Option<ToolResult> {
    let result = match name {
        "search_notes" => search_notes(ctx, args),
        "get_note" => get_note(ctx, args),
        "list_tags" => ctx.state.db.list_tags().map(|tags| json!({ "tags": tags })),
        "create_note" => create_note(ctx, args),
        "update_note" => update_note(ctx, args),
        "append_to_note" => append_to_note(ctx, args),
        "add_tab" => add_tab(ctx, args),
        "set_reminder" => set_reminder(ctx, args),
        "archive_note" => archive_note(ctx, args),
        "trash_note" => trash_note(ctx, args),
        "restore_note" => restore_note(ctx, args),
        "delete_permanently" => delete_permanently(ctx, args),
        "bulk_update_notes" => bulk_update_notes(ctx, args),
        "create_backup" => create_backup(ctx),
        "list_backups" => list_backups(ctx),
        "restore_backup" => restore_backup(ctx, args),
        _ => return None,
    };
    Some(result)
}

// ---------------------------------------------------------------------------------------
// Arguments and shared checks
// ---------------------------------------------------------------------------------------

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("\"{key}\" must be a string.")),
    }
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    opt_str(args, key)?
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("\"{key}\" is required."))
}

fn opt_bool(args: &Value, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("\"{key}\" must be true or false.")),
    }
}

fn opt_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("\"{key}\" must be a positive whole number.")),
    }
}

/// A list of strings (a single string counts as a list of one).
/// Longest tag and most tags on one note: what the app keeps (see
/// `models::normalize_tags_for_locale`); longer or extra tags would be dropped silently.
const MAX_TAG_CHARS: usize = 28;
const MAX_TAGS_PER_NOTE: usize = 10;

/// `opt_list` for tags, refusing tags the app would drop.
fn opt_tags(args: &Value) -> Result<Option<Vec<String>>, String> {
    let Some(tags) = opt_list(args, "tags")? else {
        return Ok(None);
    };
    let too_long: Vec<&str> = tags
        .iter()
        .map(|t| t.trim().trim_start_matches('#').trim())
        .filter(|t| t.chars().count() > MAX_TAG_CHARS)
        .collect();
    if !too_long.is_empty() {
        return Err(format!(
            "A tag can be at most {MAX_TAG_CHARS} characters: {}.",
            too_long.join(", ")
        ));
    }
    let distinct: std::collections::HashSet<String> = tags
        .iter()
        .map(|t| fold_for_match(t.trim().trim_start_matches('#').trim()))
        .filter(|t| !t.is_empty())
        .collect();
    if distinct.len() > MAX_TAGS_PER_NOTE {
        return Err(format!("A note can have at most {MAX_TAGS_PER_NOTE} tags."));
    }
    Ok(Some(tags))
}

fn opt_list(args: &Value, key: &str) -> Result<Option<Vec<String>>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(vec![s.clone()])),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("\"{key}\" must be a list of strings."))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(format!("\"{key}\" must be a list of strings.")),
    }
}

fn opt_color(args: &Value) -> Result<Option<String>, String> {
    match opt_str(args, "color")? {
        None => Ok(None),
        Some(raw) => {
            let color = raw.trim().to_ascii_lowercase();
            if NOTE_COLORS.contains(&color.as_str()) {
                Ok(Some(color))
            } else {
                Err(format!("Unknown color \"{raw}\". Use one of: {}.", NOTE_COLORS.join(", ")))
            }
        }
    }
}

fn load_note(ctx: &Context, id: &str) -> Result<NoteRecord, String> {
    ctx.state.db.get_note(id)?.ok_or_else(|| {
        format!("No note with id \"{id}\". Use search_notes to find notes and their ids.")
    })
}

fn section(is_archived: bool, deleted_at: &Option<String>) -> &'static str {
    if deleted_at.is_some() {
        "trash"
    } else if is_archived {
        "archived"
    } else {
        "active"
    }
}

fn snippet(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(SNIPPET_CHARS) {
        Some((idx, _)) => format!("{}…", &flat[..idx]),
        None => flat,
    }
}

/// A note without its content.
fn record_json(note: &NoteRecord) -> Value {
    let (done, total) = note
        .tabs
        .iter()
        .map(|tab| count_checklist_progress(&tab.content))
        .fold((0, 0), |acc, (d, t)| (acc.0 + d, acc.1 + t));
    let mut v = json!({
        "id": note.id,
        "title": note.title,
        "tags": note.tags,
        "color": note.color,
        "section": section(note.is_archived, &note.deleted_at),
        "hidden": note.window.is_obscured,
        "locked": note.window.is_locked,
        "window_open": note.window.is_open,
        "tab_count": note.tabs.len(),
        "reminder_at": note.reminder_at,
        "created_at": note.created_at,
        "updated_at": note.updated_at,
    });
    if total > 0 {
        v["checklist"] = json!({ "done": done, "total": total });
    }
    v
}

fn summary_json(note: &NoteSummary, reveal: bool) -> Value {
    let mut v = json!({
        "id": note.id,
        "title": note.title,
        "tags": note.tags,
        "color": note.color,
        "section": section(note.is_archived, &note.deleted_at),
        "hidden": note.window.is_obscured,
        "tab_count": note.tab_count,
        "reminder_at": note.reminder_at,
        "updated_at": note.updated_at,
    });
    if note.checklist_total > 0 {
        v["checklist"] = json!({ "done": note.checklist_done, "total": note.checklist_total });
    }
    if !note.window.is_obscured || reveal {
        let with_text = |tab: &&crate::models::NoteTabSummary| !tab.plain_text.trim().is_empty();
        let tab = note
            .tabs
            .iter()
            .filter(with_text)
            .find(|tab| tab.id == note.active_tab_id)
            .or_else(|| note.tabs.iter().find(with_text));
        if let Some(tab) = tab {
            v["snippet"] = json!(snippet(&tab.plain_text));
        }
    }
    v
}

fn pick_tab<'a>(note: &'a NoteRecord, selector: Option<&str>) -> Result<&'a NoteTab, String> {
    let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) else {
        return note
            .tabs
            .iter()
            .find(|tab| tab.id == note.active_tab_id)
            .or_else(|| note.tabs.first())
            .ok_or_else(|| "This note has no tabs.".to_string());
    };
    if let Some(tab) = note.tabs.iter().find(|tab| tab.id == sel) {
        return Ok(tab);
    }
    if let Ok(position) = sel.parse::<usize>() {
        if position >= 1 && position <= note.tabs.len() {
            return Ok(&note.tabs[position - 1]);
        }
    }
    let folded = fold_for_match(sel);
    if let Some(tab) = note.tabs.iter().find(|tab| fold_for_match(tab.title.trim()) == folded) {
        return Ok(tab);
    }
    let names: Vec<String> = note
        .tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| format!("{} \"{}\"", i + 1, tab.title))
        .collect();
    Err(format!("No tab \"{sel}\" in this note. Its tabs: {}.", names.join(", ")))
}

/// Notes in the trash are restored before they change; locked notes keep their text.
fn ensure_writable(note: &NoteRecord, changes_text: bool) -> Result<(), String> {
    if note.deleted_at.is_some() {
        return Err(format!(
            "\"{}\" is in the trash. Restore it with restore_note first, if the user wants it changed.",
            note.title
        ));
    }
    if changes_text && note.window.is_locked {
        return Err(format!(
            "\"{}\" is locked in Stash, so its text cannot change. Ask the user to unlock it first.",
            note.title
        ));
    }
    Ok(())
}

/// Refuses to change notes that have unsaved typing in their open window.
fn ensure_not_busy(ctx: &Context, ids: &[String]) -> Result<(), String> {
    let busy = ctx.link.busy_notes(ids).map_err(|why| {
        format!(
            "Nothing was changed: Stash is running but did not answer ({why}), so it cannot tell whether the user is typing in this note. If Stash runs as administrator, run it and the AI client the same way; otherwise try again in a moment."
        )
    })?;
    if busy.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = busy
        .iter()
        .map(|id| match ctx.state.db.get_note(id) {
            Ok(Some(note)) if !note.title.trim().is_empty() => format!("\"{}\"", note.title),
            _ => format!("note {id}"),
        })
        .collect();
    Err(format!(
        "Nothing was changed: the user is typing in {} right now and the latest typing may not be saved yet. Try again in a few seconds.",
        names.join(", ")
    ))
}

/// The pictures and file chips a note already has: Markdown written into it may show them
/// again (see `markdown::NoteAssets`).
fn assets_of(note: &NoteRecord) -> NoteAssets {
    let mut assets = NoteAssets::default();
    for tab in &note.tabs {
        assets.collect(&tab.content);
    }
    assets
}

fn convert(markdown: &str, assets: &NoteAssets) -> Result<(String, String), String> {
    if markdown.len() > MAX_MARKDOWN_BYTES {
        return Err(format!(
            "The content is too long ({} KB); a note takes at most {} KB.",
            markdown.len() / 1024,
            MAX_MARKDOWN_BYTES / 1024
        ));
    }
    let html = markdown_to_html_in_note(markdown, assets);
    let plain = plain_text_from_html(&html);
    Ok((html, plain))
}

fn safety_backup(ctx: &Context, label: &str) -> Result<String, String> {
    backups::write_snapshot(&ctx.state.db, &ctx.state.backups_dir, BackupKind::Safety, label)
        .map(|snapshot| snapshot.name)
        .map_err(|err| {
            format!("Nothing was changed: the automatic backup before this change failed ({err}).")
        })
}

fn parse_reminder(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if DateTime::parse_from_rfc3339(s).is_ok() {
        return Ok(normalize_iso(s));
    }
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, format) {
            let local = Local
                .from_local_datetime(&naive)
                .earliest()
                .ok_or_else(|| format!("{s} does not exist in the local time zone (a clock change)."))?;
            return Ok(local
                .with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Millis, true));
        }
    }
    Err(format!(
        "Cannot read the time \"{s}\". Use ISO 8601, like 2026-12-10T09:00:00+03:00, or 2026-12-10T09:00 for local time."
    ))
}

// ---------------------------------------------------------------------------------------
// Read
// ---------------------------------------------------------------------------------------

fn search_notes(ctx: &Context, args: &Value) -> ToolResult {
    let query = opt_str(args, "query")?.unwrap_or("").trim();
    let wanted = opt_str(args, "section")?.unwrap_or("active");
    if !matches!(wanted, "active" | "archived" | "trash" | "all") {
        return Err("\"section\" must be active, archived, trash or all.".to_string());
    }
    let tag = opt_str(args, "tag")?
        .map(|t| fold_for_match(t.trim().trim_start_matches('#').trim()))
        .filter(|t| !t.is_empty());
    let limit = opt_u64(args, "limit")?.unwrap_or(20).clamp(1, 100) as usize;
    let reveal = opt_bool(args, "include_hidden_content")?.unwrap_or(false);

    let folded = fold_for_match(query.trim_start_matches('#').trim());
    let hits: HashSet<String> = if folded.is_empty() {
        HashSet::new()
    } else {
        ctx.state.db.search_note_ids(query)?.into_iter().collect()
    };
    let summaries = ctx.state.db.list_note_summaries()?;
    let found: Vec<&NoteSummary> = summaries
        .iter()
        .filter(|note| {
            if wanted != "all" && section(note.is_archived, &note.deleted_at) != wanted {
                return false;
            }
            if let Some(tag) = &tag {
                if !note.tags.iter().any(|t| fold_for_match(t) == *tag) {
                    return false;
                }
            }
            if folded.is_empty() {
                return true;
            }
            let by_title_or_tag = fold_for_match(&note.title).contains(&folded)
                || note.tags.iter().any(|t| fold_for_match(t).contains(&folded));
            // A hidden note's text stays out of search, so a match cannot give it away
            if note.window.is_obscured && !reveal {
                return by_title_or_tag;
            }
            by_title_or_tag || hits.contains(&note.id)
        })
        .collect();

    Ok(json!({
        "total": found.len(),
        "notes": found.iter().take(limit).map(|note| summary_json(note, reveal)).collect::<Vec<_>>(),
    }))
}

fn get_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let reveal = opt_bool(args, "include_hidden_content")?.unwrap_or(false);
    let note = load_note(ctx, id)?;
    let tabs: Vec<&NoteTab> = match opt_str(args, "tab")? {
        Some(sel) => vec![pick_tab(&note, Some(sel))?],
        None => note.tabs.iter().collect(),
    };
    let withhold = note.window.is_obscured && !reveal;
    let tabs_json: Vec<Value> = tabs
        .iter()
        .map(|tab| {
            let mut v = json!({
                "id": tab.id,
                "position": tab.position + 1,
                "active": tab.id == note.active_tab_id,
            });
            if !withhold {
                v["title"] = json!(tab.title);
                v["markdown"] = json!(html_to_markdown(&tab.content));
            }
            v
        })
        .collect();
    let mut out = record_json(&note);
    out["tabs"] = json!(tabs_json);
    if withhold {
        out["content_withheld"] = json!(
            "The user hid this note in Stash, so its content is left out. Ask for it with include_hidden_content: true only if the user asked for this note's content."
        );
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// Write
// ---------------------------------------------------------------------------------------

fn create_note(ctx: &Context, args: &Value) -> ToolResult {
    let title = opt_str(args, "title")?.unwrap_or("").trim().to_string();
    let content = opt_str(args, "content")?.unwrap_or("");
    let tags = opt_tags(args)?;
    let color = opt_color(args)?;
    let open = opt_bool(args, "open_window")?.unwrap_or(false);
    let (html, plain) = convert(content, &NoteAssets::default())?;

    let created = ctx.state.create_note(CreateNoteInput {
        title: Some(title),
        content: Some(html),
        plain_text: Some(plain),
        color,
        tags,
    })?;
    // It shows up in the Hub; a window opens only when asked for
    ctx.state.db.set_window_open(&created.id, false)?;
    ctx.link.notes_changed(&[created.id.clone()]);
    let opened = open && ctx.link.open_note(&created.id);

    let mut out = record_json(&load_note(ctx, &created.id)?);
    out["window_open"] = json!(opened);
    if open && !opened {
        out["note"] = json!("Stash is not running, so no window opened; the note is in the Hub.");
    }
    Ok(out)
}

fn update_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let title = opt_str(args, "title")?;
    let content = opt_str(args, "content")?;
    let tags = opt_tags(args)?;
    let color = opt_color(args)?;
    if title.is_none() && content.is_none() && tags.is_none() && color.is_none() {
        return Err("Nothing to change: give a title, content, tags or color.".to_string());
    }

    let note = load_note(ctx, id)?;
    let changes_text = title.is_some() || content.is_some();
    ensure_writable(&note, changes_text)?;
    let tab_id = if changes_text {
        Some(pick_tab(&note, opt_str(args, "tab")?)?.id.clone())
    } else {
        None
    };
    let assets = assets_of(&note);
    let converted = content.map(|md| convert(md, &assets)).transpose()?;
    ensure_not_busy(ctx, &[note.id.clone()])?;

    let now = utc_now_iso();
    if let Some(color) = &color {
        note_ops::set_color(&ctx.state.db, id, color)?;
    }
    if let Some(tags) = tags {
        let normalized = ctx.state.db.normalize_tags(tags);
        ctx.state.db.update_note_tags(id, &normalized, &now)?;
    }
    if let Some(tab_id) = tab_id {
        let fresh = load_note(ctx, id)?;
        let tab = fresh
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .ok_or("The tab is gone.")?;
        let (html, plain) = converted.unwrap_or_else(|| (tab.content.clone(), tab.plain_text.clone()));
        let title = title.map(|t| t.trim().to_string());
        ctx.state
            .db
            .update_tab_content(id, &tab_id, title.as_deref(), &html, &plain, &now)?;
    }
    ctx.link.notes_changed(&[id.to_string()]);
    let mut out = record_json(&load_note(ctx, id)?);
    if changes_text {
        warn_if_typing_started(ctx, id, &mut out);
    }
    Ok(out)
}

/// The user may start typing between the check and the write: their window then saves its
/// copy over this change a moment later. Says so, instead of a plain success.
fn warn_if_typing_started(ctx: &Context, id: &str, out: &mut Value) {
    if matches!(ctx.link.busy_notes(&[id.to_string()]), Ok(busy) if !busy.is_empty()) {
        out["warning"] = json!("The user started typing in this note just as the change was saved, so their window may save over it. Check with get_note in a few seconds.");
    }
}

fn has_no_content(html: &str) -> bool {
    plain_text_from_html(html).trim().is_empty()
        && !html.contains("<img")
        && !html.contains("file-chip")
        && !html.contains("<hr")
}

fn append_to_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let content = req_str(args, "content")?;
    let note = load_note(ctx, id)?;
    ensure_writable(&note, true)?;
    let tab = pick_tab(&note, opt_str(args, "tab")?)?;
    let (added, _) = convert(content, &assets_of(&note))?;
    ensure_not_busy(ctx, &[note.id.clone()])?;

    // Appended to the tab as stored at the moment of writing, not to the copy read above
    // (another client, or the user's window, may have saved since)
    ctx.state.db.update_tab_with(id, &tab.id, &utc_now_iso(), |current| {
        let combined = if has_no_content(current) {
            added
        } else {
            format!("{current}{added}")
        };
        let plain = plain_text_from_html(&combined);
        (combined, plain)
    })?;
    ctx.link.notes_changed(&[id.to_string()]);
    let mut out = record_json(&load_note(ctx, id)?);
    out["tab_id"] = json!(tab.id);
    warn_if_typing_started(ctx, id, &mut out);
    Ok(out)
}

fn add_tab(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let note = load_note(ctx, id)?;
    ensure_writable(&note, true)?;
    if note.tabs.len() >= MAX_TABS_PER_NOTE {
        return Err(format!(
            "\"{}\" already has {MAX_TABS_PER_NOTE} tabs, the most a note can have.",
            note.title
        ));
    }
    let title = opt_str(args, "title")?.map(|t| t.trim().to_string());
    let assets = assets_of(&note);
    let converted = opt_str(args, "content")?
        .map(|md| convert(md, &assets))
        .transpose()?;
    ensure_not_busy(ctx, &[note.id.clone()])?;

    // The note keeps showing the tab it shows: an open window does not jump
    let (_, tab_id) = note_ops::add_tab(&ctx.state.db, id, title, false)?;
    if let Some((html, plain)) = converted {
        ctx.state
            .db
            .update_tab_content(id, &tab_id, None, &html, &plain, &utc_now_iso())?;
    }
    ctx.link.notes_changed(&[id.to_string()]);
    let mut out = record_json(&load_note(ctx, id)?);
    out["tab_id"] = json!(tab_id);
    Ok(out)
}

fn set_reminder(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let reminder = match args.get("reminder_at") {
        None => {
            return Err(
                "\"reminder_at\" is required: an ISO 8601 time, or null to clear the reminder."
                    .to_string(),
            )
        }
        Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => Some(parse_reminder(s)?),
        Some(_) => return Err("\"reminder_at\" must be a string or null.".to_string()),
    };
    let note = load_note(ctx, id)?;
    ensure_writable(&note, false)?;
    ctx.state
        .db
        .set_note_reminder(id, reminder.as_deref(), &utc_now_iso())?;
    ctx.link.notes_changed(&[id.to_string()]);

    let mut out = record_json(&load_note(ctx, id)?);
    if let Some(at) = reminder.as_deref().and_then(|r| DateTime::parse_from_rfc3339(r).ok()) {
        out["reminder_local"] = json!(at
            .with_timezone(&Local)
            .to_rfc3339_opts(SecondsFormat::Secs, false));
    }
    Ok(out)
}

fn archive_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let archived = opt_bool(args, "archived")?.unwrap_or(true);
    let note = load_note(ctx, id)?;
    ensure_writable(&note, false)?;
    if note.is_archived == archived {
        let mut out = record_json(&note);
        out["unchanged"] = json!(true);
        return Ok(out);
    }
    ensure_not_busy(ctx, &[note.id.clone()])?;
    let record = note_ops::set_archived(&ctx.state.db, id, archived)?;
    ctx.link.notes_changed(&[id.to_string()]);
    Ok(record_json(&record))
}

fn trash_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let note = load_note(ctx, id)?;
    if note.deleted_at.is_some() {
        let mut out = record_json(&note);
        out["unchanged"] = json!(true);
        return Ok(out);
    }
    ensure_not_busy(ctx, &[note.id.clone()])?;
    let record = note_ops::move_to_trash(&ctx.state.db, id)?;
    ctx.link.notes_changed(&[id.to_string()]);
    let mut out = record_json(&record);
    out["note"] = json!("In the trash: restore_note brings it back.");
    Ok(out)
}

fn restore_note(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let note = load_note(ctx, id)?;
    let record = if note.deleted_at.is_some() {
        note_ops::restore_from_trash(&ctx.state.db, id)?
    } else if note.is_archived {
        note_ops::set_archived(&ctx.state.db, id, false)?
    } else {
        let mut out = record_json(&note);
        out["unchanged"] = json!(true);
        return Ok(out);
    };
    ctx.link.notes_changed(&[id.to_string()]);
    Ok(record_json(&record))
}

fn delete_permanently(ctx: &Context, args: &Value) -> ToolResult {
    let id = req_str(args, "note_id")?;
    let note = load_note(ctx, id)?;
    if note.deleted_at.is_none() {
        return Err(format!(
            "\"{}\" is not in the trash, so it was not deleted. Move it to the trash with trash_note first (the user can still restore it from there).",
            note.title
        ));
    }
    let short_id: String = note.id.chars().take(8).collect();
    let backup = backups::write_deleted_notes(&ctx.state.backups_dir, &[note.clone()], &short_id)
        .map(|snapshot| snapshot.name)
        .map_err(|err| {
            format!("Nothing was deleted: saving the note to a backup first failed ({err}).")
        })?;
    ctx.state.db.delete_note_permanently(id)?;
    ctx.link.notes_changed(&[id.to_string()]);
    Ok(json!({
        "deleted": id,
        "title": note.title,
        "backup": backup,
        "note": "The note was saved to this backup first, which is never pruned: restore_backup with this name brings it back.",
    }))
}

fn bulk_update_notes(ctx: &Context, args: &Value) -> ToolResult {
    let mut ids: Vec<String> = Vec::new();
    for id in opt_list(args, "note_ids")?.unwrap_or_default() {
        let id = id.trim().to_string();
        if !id.is_empty() && !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("\"note_ids\" is required.".to_string());
    }
    if ids.len() > MAX_BULK_NOTES {
        return Err(format!("At most {MAX_BULK_NOTES} notes at once."));
    }
    let action = req_str(args, "action")?;
    let tags = opt_tags(args)?.unwrap_or_default();
    let color = opt_color(args)?;
    match action {
        "archive" | "unarchive" | "trash" | "restore" => {}
        "add_tags" | "remove_tags" if tags.is_empty() => {
            return Err(format!("\"{action}\" needs \"tags\"."));
        }
        "add_tags" | "remove_tags" => {}
        "set_color" if color.is_none() => return Err("\"set_color\" needs \"color\".".to_string()),
        "set_color" => {}
        _ => {
            return Err(format!(
                "Unknown action \"{action}\". Use archive, unarchive, trash, restore, add_tags, remove_tags or set_color."
            ))
        }
    }

    let mut notes = Vec::with_capacity(ids.len());
    let mut missing = Vec::new();
    for id in &ids {
        match ctx.state.db.get_note(id)? {
            Some(note) => notes.push(note),
            None => missing.push(id.clone()),
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "Nothing was changed: no notes with ids {}.",
            missing.join(", ")
        ));
    }
    ensure_not_busy(ctx, &ids)?;
    let backup = safety_backup(ctx, "before-bulk")?;

    let db = &ctx.state.db;
    let now = utc_now_iso();
    let remove: Vec<String> = tags
        .iter()
        .map(|t| fold_for_match(t.trim().trim_start_matches('#').trim()))
        .collect();
    let mut changed: Vec<String> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    // Notes that took only some of the tags (a note keeps at most MAX_TAGS_PER_NOTE)
    let mut not_added: Vec<Value> = Vec::new();
    for note in &notes {
        let in_trash = note.deleted_at.is_some();
        let outcome: Result<bool, String> = match action {
            "archive" if in_trash => Err("in the trash".to_string()),
            "archive" if note.is_archived => Ok(false),
            "archive" => note_ops::set_archived(db, &note.id, true).map(|_| true),
            "unarchive" if in_trash || !note.is_archived => Ok(false),
            "unarchive" => note_ops::set_archived(db, &note.id, false).map(|_| true),
            "trash" if in_trash => Ok(false),
            "trash" => note_ops::move_to_trash(db, &note.id).map(|_| true),
            "restore" if in_trash => note_ops::restore_from_trash(db, &note.id).map(|_| true),
            "restore" if note.is_archived => note_ops::set_archived(db, &note.id, false).map(|_| true),
            "restore" => Ok(false),
            // Notes in the trash are restored before they are edited (as update_note says)
            "add_tags" | "remove_tags" | "set_color" if in_trash => Err("in the trash".to_string()),
            "add_tags" => {
                let mut all = note.tags.clone();
                all.extend(tags.iter().cloned());
                let normalized = db.normalize_tags(all);
                let missing: Vec<&String> = tags
                    .iter()
                    .filter(|tag| {
                        let key = fold_for_match(tag.trim().trim_start_matches('#').trim());
                        !key.is_empty() && !normalized.iter().any(|t| fold_for_match(t) == key)
                    })
                    .collect();
                if !missing.is_empty() {
                    not_added.push(json!({
                        "id": note.id,
                        "tags": missing,
                        "reason": format!("a note has at most {MAX_TAGS_PER_NOTE} tags"),
                    }));
                }
                if normalized == note.tags {
                    if missing.is_empty() {
                        Ok(false)
                    } else {
                        Err(format!("already has {MAX_TAGS_PER_NOTE} tags"))
                    }
                } else {
                    db.update_note_tags(&note.id, &normalized, &now).map(|_| true)
                }
            }
            "remove_tags" => {
                let kept: Vec<String> = note
                    .tags
                    .iter()
                    .filter(|t| !remove.contains(&fold_for_match(t)))
                    .cloned()
                    .collect();
                if kept.len() == note.tags.len() {
                    Ok(false)
                } else {
                    db.update_note_tags(&note.id, &kept, &now).map(|_| true)
                }
            }
            "set_color" => match &color {
                Some(c) if *c == note.color => Ok(false),
                Some(c) => note_ops::set_color(db, &note.id, c).map(|_| true),
                None => Ok(false),
            },
            _ => Ok(false),
        };
        match outcome {
            Ok(true) => changed.push(note.id.clone()),
            Ok(false) => skipped.push(json!({ "id": note.id, "reason": "already so" })),
            Err(reason) => skipped.push(json!({ "id": note.id, "reason": reason })),
        }
    }
    ctx.link.notes_changed(&changed);
    let mut out = json!({
        "action": action,
        "changed": changed,
        "skipped": skipped,
        "backup": backup,
    });
    if !not_added.is_empty() {
        out["not_added"] = json!(not_added);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------------------

fn create_backup(ctx: &Context) -> ToolResult {
    let snapshot =
        backups::write_snapshot(&ctx.state.db, &ctx.state.backups_dir, BackupKind::Manual, "")?;
    Ok(json!({
        "name": snapshot.name,
        "path": snapshot.path.to_string_lossy(),
        "notes": snapshot.note_count,
    }))
}

fn list_backups(ctx: &Context) -> ToolResult {
    let list = backups::list_backups(&ctx.state.backups_dir)?;
    Ok(json!({
        "folder": ctx.state.backups_dir.to_string_lossy(),
        "backups": list,
    }))
}

fn restore_backup(ctx: &Context, args: &Value) -> ToolResult {
    let name = req_str(args, "name")?;
    let notes = backups::read_backup(&ctx.state.backups_dir, name)?;
    let total = notes.len();
    let safety = safety_backup(ctx, "before-restore")?;
    let prepared = note_ops::prepare_import(&ctx.state.db, notes);
    let applied = ctx.state.db.import_notes_safe(prepared)?;
    let ids: Vec<String> = applied.iter().map(|note| note.id.clone()).collect();
    ctx.link.notes_changed(&ids);
    Ok(json!({
        "restored_from": name,
        "notes_in_backup": total,
        "brought_back_or_updated": ids.len(),
        "kept_as_they_are": total - ids.len(),
        "safety_backup": safety,
        "note": "Notes whose current copy is as new as the backup's or newer were kept as they are.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::db::Database;

    #[derive(Default)]
    struct Recorder {
        busy: RefCell<Vec<String>>,
        changed: RefCell<Vec<String>>,
        running: bool,
        unreachable: std::cell::Cell<bool>,
        /// From this many busy checks on, every note counts as busy (typing starts mid-call)
        busy_after_checks: std::cell::Cell<Option<usize>>,
        checks: std::cell::Cell<usize>,
    }

    struct MockLink(Rc<Recorder>);

    impl AppLink for MockLink {
        fn busy_notes(&self, ids: &[String]) -> Result<Vec<String>, String> {
            if self.0.unreachable.get() {
                return Err("access denied".to_string());
            }
            let checks = self.0.checks.get();
            self.0.checks.set(checks + 1);
            if self.0.busy_after_checks.get().is_some_and(|n| checks >= n) {
                return Ok(ids.to_vec());
            }
            let busy = self.0.busy.borrow();
            Ok(ids.iter().filter(|id| busy.contains(id)).cloned().collect())
        }
        fn notes_changed(&self, ids: &[String]) {
            self.0.changed.borrow_mut().extend(ids.iter().cloned());
        }
        fn open_note(&self, _id: &str) -> bool {
            self.0.running
        }
    }

    struct Fixture {
        ctx: Context,
        app: Rc<Recorder>,
        dir: std::path::PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn fixture() -> Fixture {
        let dir = std::env::temp_dir().join(format!("stash-mcp-{}", uuid::Uuid::new_v4()));
        let db = Database::init(&dir.join("stash.db")).expect("init db");
        let app = Rc::new(Recorder::default());
        Fixture {
            ctx: Context {
                state: AppState::new(db, dir.join("attachments"), dir.join("backups")),
                link: Box::new(MockLink(app.clone())),
            },
            app,
            dir,
        }
    }

    fn ok(f: &Fixture, name: &str, args: Value) -> Value {
        match call(&f.ctx, name, &args).expect("known tool") {
            Ok(value) => value,
            Err(message) => panic!("{name} failed: {message}"),
        }
    }

    fn err(f: &Fixture, name: &str, args: Value) -> String {
        match call(&f.ctx, name, &args).expect("known tool") {
            Ok(value) => panic!("{name} should fail, got {value}"),
            Err(message) => message,
        }
    }

    fn new_note(f: &Fixture, title: &str, content: &str) -> String {
        ok(f, "create_note", json!({ "title": title, "content": content }))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn backup_names(f: &Fixture, kind: &str) -> Vec<String> {
        backups::list_backups(&f.ctx.state.backups_dir)
            .unwrap()
            .into_iter()
            .filter(|b| b.kind == kind)
            .map(|b| b.name)
            .collect()
    }

    #[test]
    fn every_tool_has_a_schema_and_the_right_safety_hints() {
        let defs = definitions();
        let names: Vec<&str> = defs.iter().map(|d| d["name"].as_str().unwrap()).collect();
        for name in &names {
            assert!(call(&fixture().ctx, name, &json!({})).is_some(), "{name} has no handler");
        }
        let hint = |name: &str, key: &str| {
            defs.iter().find(|d| d["name"] == name).unwrap()["annotations"][key].clone()
        };
        for name in ["search_notes", "get_note", "list_tags", "list_backups"] {
            assert_eq!(hint(name, "readOnlyHint"), json!(true), "{name}");
        }
        for name in ["delete_permanently", "restore_backup", "bulk_update_notes"] {
            assert_eq!(hint(name, "destructiveHint"), json!(true), "{name}");
            assert_eq!(hint(name, "readOnlyHint"), json!(false), "{name}");
        }
        for name in ["create_note", "update_note", "append_to_note", "trash_note", "create_backup"] {
            assert_eq!(hint(name, "destructiveHint"), json!(false), "{name}");
        }
        assert_eq!(names.len(), 16);
        assert!(call(&fixture().ctx, "format_disk", &json!({})).is_none());
    }

    #[test]
    fn created_notes_land_in_the_hub_without_a_window_and_read_back_as_markdown() {
        let f = fixture();
        let created = ok(
            &f,
            "create_note",
            json!({
                "title": "Groceries",
                "content": "## Today\n\n- [ ] milk\n- [x] bread",
                "tags": ["#Home"],
                "color": "Sage"
            }),
        );
        let id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["window_open"], json!(false));
        assert_eq!(created["color"], json!("sage"));
        assert_eq!(created["tags"], json!(["home"]));
        assert_eq!(created["checklist"], json!({ "done": 1, "total": 2 }));
        assert_eq!(*f.app.changed.borrow(), vec![id.clone()]);

        let stored = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert!(!stored.window.is_open);
        assert_eq!(stored.tabs[0].plain_text, "Today\n\n\nmilk\n\nbread");

        let read = ok(&f, "get_note", json!({ "note_id": id }));
        assert_eq!(read["tabs"][0]["markdown"], json!("## Today\n\n- [ ] milk\n- [x] bread"));

        let found = ok(&f, "search_notes", json!({ "query": "bread" }));
        assert_eq!(found["total"], json!(1));
        assert_eq!(found["notes"][0]["id"], json!(id));
        assert_eq!(ok(&f, "list_tags", json!({}))["tags"], json!(["home"]));

        assert!(err(&f, "create_note", json!({ "color": "neon" })).contains("Unknown color"));
    }

    #[test]
    fn open_window_asks_the_running_app() {
        let f = fixture();
        let created = ok(&f, "create_note", json!({ "title": "x", "open_window": true }));
        assert_eq!(created["window_open"], json!(false));
        assert!(created["note"].as_str().unwrap().contains("not running"));
    }

    #[test]
    fn update_append_and_add_tab_change_the_note() {
        let f = fixture();
        let id = new_note(&f, "Plan", "first");

        let updated = ok(
            &f,
            "update_note",
            json!({ "note_id": id, "title": "Plan B", "tags": ["work"], "color": "sky" }),
        );
        assert_eq!(updated["title"], json!("Plan B"));
        assert_eq!(updated["tags"], json!(["work"]));
        assert_eq!(updated["color"], json!("sky"));
        // A title change keeps the content
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs[0].content, "<p>first</p>");

        ok(&f, "update_note", json!({ "note_id": id, "content": "**second**" }));
        ok(&f, "append_to_note", json!({ "note_id": id, "content": "- third" }));
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(
            note.tabs[0].content,
            "<p><strong>second</strong></p><ul><li><p>third</p></li></ul>"
        );
        assert_eq!(note.tabs[0].plain_text, "second\n\n\nthird");

        let with_tab = ok(&f, "add_tab", json!({ "note_id": id, "title": "Ideas", "content": "idea" }));
        let tab_id = with_tab["tab_id"].as_str().unwrap();
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs.len(), 2);
        assert_eq!(note.active_tab_id, note.tabs[0].id, "the shown tab stays");
        assert_eq!(note.tabs[1].id, tab_id);
        assert_eq!(note.tabs[1].plain_text, "idea");

        // Tabs by position or title
        ok(&f, "update_note", json!({ "note_id": id, "tab": "ideas", "content": "new idea" }));
        let read = ok(&f, "get_note", json!({ "note_id": id, "tab": "2" }));
        assert_eq!(read["tabs"][0]["markdown"], json!("new idea"));
        assert!(err(&f, "get_note", json!({ "note_id": id, "tab": "9" })).contains("No tab"));
        assert!(err(&f, "update_note", json!({ "note_id": id })).contains("Nothing to change"));
        assert!(err(&f, "update_note", json!({ "note_id": "nope", "title": "x" })).contains("No note"));
    }

    #[test]
    fn appending_to_an_empty_tab_does_not_leave_an_empty_line() {
        let f = fixture();
        let id = new_note(&f, "Empty", "");
        ok(&f, "append_to_note", json!({ "note_id": id, "content": "hello" }));
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs[0].content, "<p>hello</p>");
    }

    #[test]
    fn a_note_being_typed_in_is_never_changed_underneath() {
        let f = fixture();
        let id = new_note(&f, "Draft", "typed text");
        f.app.busy.borrow_mut().push(id.clone());
        f.app.changed.borrow_mut().clear();

        for (tool, args) in [
            ("update_note", json!({ "note_id": id, "content": "AI text" })),
            ("append_to_note", json!({ "note_id": id, "content": "more" })),
            ("add_tab", json!({ "note_id": id })),
            ("archive_note", json!({ "note_id": id })),
            ("trash_note", json!({ "note_id": id })),
            ("bulk_update_notes", json!({ "note_ids": [id], "action": "add_tags", "tags": ["x"] })),
        ] {
            let message = err(&f, tool, args);
            assert!(message.contains("typing"), "{tool}: {message}");
        }
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs.len(), 1);
        assert_eq!(note.tabs[0].plain_text, "typed text");
        assert!(note.deleted_at.is_none() && !note.is_archived && note.tags.is_empty());
        assert!(f.app.changed.borrow().is_empty());

        // Once the typing is saved, the change goes through
        f.app.busy.borrow_mut().clear();
        ok(&f, "update_note", json!({ "note_id": id, "content": "AI text" }));
    }

    #[test]
    fn typing_that_starts_during_a_write_is_reported_back() {
        let f = fixture();
        let id = new_note(&f, "Draft", "old");
        f.app.checks.set(0);
        f.app.busy_after_checks.set(Some(1));
        let out = ok(&f, "update_note", json!({ "note_id": id, "content": "new" }));
        assert!(out["warning"].as_str().unwrap().contains("started typing"), "{out}");
        f.app.checks.set(0);
        let out = ok(&f, "append_to_note", json!({ "note_id": id, "content": "more" }));
        assert!(out["warning"].is_string(), "{out}");
        // Changes that leave the text alone need no warning
        f.app.checks.set(0);
        let out = ok(&f, "update_note", json!({ "note_id": id, "tags": ["x"] }));
        assert!(out.get("warning").is_none(), "{out}");
    }

    #[test]
    fn a_running_app_that_cannot_be_asked_blocks_changes() {
        let f = fixture();
        let id = new_note(&f, "Draft", "typed text");
        f.app.unreachable.set(true);
        let message = err(&f, "update_note", json!({ "note_id": id, "content": "AI text" }));
        assert!(message.contains("did not answer"), "{message}");
        assert!(message.contains("access denied"), "{message}");
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs[0].plain_text, "typed text");
        // Reading still works
        ok(&f, "get_note", json!({ "note_id": id }));
    }

    #[test]
    fn rewriting_a_note_keeps_its_pictures_colors_and_files() {
        let f = fixture();
        let id = new_note(&f, "Rich", "x");
        let tab = f.ctx.state.db.get_note(&id).unwrap().unwrap().active_tab_id;
        let html = concat!(
            "<p><span style=\"color: #ff0000\">red</span> <u>under</u> ",
            "<span path=\"C:\\a.txt\" name=\"a.txt\" isdir=\"false\" data-type=\"file-chip\"></span></p>",
            "<img src=\"data:image/png;base64,iVBORw0KGgo=\">"
        );
        f.ctx
            .state
            .db
            .update_tab_content(&id, &tab, None, html, "red under", &utc_now_iso())
            .unwrap();

        let read = ok(&f, "get_note", json!({ "note_id": id }));
        let md = read["tabs"][0]["markdown"].as_str().unwrap().to_string();
        assert!(md.contains("stash-image:"), "{md}");
        assert!(!md.contains("base64"), "{md}");
        ok(&f, "update_note", json!({ "note_id": id, "content": format!("{md}\n\nadded") }));

        let after = &f.ctx.state.db.get_note(&id).unwrap().unwrap().tabs[0].content;
        assert!(after.starts_with(html), "{after}");
        assert!(after.ends_with("<p>added</p>"), "{after}");
    }

    #[test]
    fn locked_and_trashed_notes_keep_their_text() {
        let f = fixture();
        let id = new_note(&f, "Locked", "keep");
        let mut win = f.ctx.state.db.get_note(&id).unwrap().unwrap().window;
        win.is_locked = true;
        f.ctx.state.db.update_window_state(&id, &win).unwrap();
        assert!(err(&f, "update_note", json!({ "note_id": id, "content": "x" })).contains("locked"));
        assert!(err(&f, "append_to_note", json!({ "note_id": id, "content": "x" })).contains("locked"));
        // Tags and color are not the text
        ok(&f, "update_note", json!({ "note_id": id, "tags": ["a"] }));

        let id2 = new_note(&f, "Old", "x");
        ok(&f, "trash_note", json!({ "note_id": id2 }));
        assert!(err(&f, "update_note", json!({ "note_id": id2, "title": "y" })).contains("trash"));
    }

    #[test]
    fn deleting_goes_through_the_trash_and_a_backup() {
        let f = fixture();
        let id = new_note(&f, "Old note", "text");

        let refused = err(&f, "delete_permanently", json!({ "note_id": id }));
        assert!(refused.contains("not in the trash"));
        assert!(f.ctx.state.db.get_note(&id).unwrap().is_some());
        assert!(backup_names(&f, "deleted").is_empty());

        let trashed = ok(&f, "trash_note", json!({ "note_id": id }));
        assert_eq!(trashed["section"], json!("trash"));
        let restored = ok(&f, "restore_note", json!({ "note_id": id }));
        assert_eq!(restored["section"], json!("active"));
        ok(&f, "trash_note", json!({ "note_id": id }));

        let deleted = ok(&f, "delete_permanently", json!({ "note_id": id }));
        assert!(f.ctx.state.db.get_note(&id).unwrap().is_none());
        let backup = deleted["backup"].as_str().unwrap().to_string();
        assert_eq!(backup_names(&f, "deleted"), vec![backup.clone()]);
        assert!(backup_names(&f, "safety").is_empty());
        assert!(f.app.changed.borrow().contains(&id));

        // The backup brings it back, still in the trash
        let back = ok(&f, "restore_backup", json!({ "name": backup }));
        assert_eq!(back["brought_back_or_updated"], json!(1));
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert!(note.deleted_at.is_some());
        assert_eq!(note.tabs[0].plain_text, "text");
        // And restoring took a safety backup of its own first
        assert_eq!(backup_names(&f, "safety").len(), 1);
    }

    #[test]
    fn restoring_a_backup_never_overwrites_newer_edits() {
        let f = fixture();
        let id = new_note(&f, "Notes", "old text");
        let manual = ok(&f, "create_backup", json!({}));
        let name = manual["name"].as_str().unwrap().to_string();
        assert_eq!(manual["notes"], json!(1));
        assert_eq!(backup_names(&f, "manual"), vec![name.clone()]);

        std::thread::sleep(std::time::Duration::from_millis(5));
        ok(&f, "update_note", json!({ "note_id": id, "content": "new text" }));
        let restored = ok(&f, "restore_backup", json!({ "name": name }));
        assert_eq!(restored["kept_as_they_are"], json!(1));
        let note = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(note.tabs[0].plain_text, "new text");

        let listed = ok(&f, "list_backups", json!({}));
        assert_eq!(listed["backups"].as_array().unwrap().len(), 2);
        assert!(err(&f, "restore_backup", json!({ "name": "..\\stash.db" })).contains("Unknown backup"));
    }

    #[test]
    fn hidden_notes_are_found_by_title_and_tags_only_and_keep_their_content() {
        let f = fixture();
        let id = ok(
            &f,
            "create_note",
            json!({ "title": "Diary", "content": "secret plans", "tags": ["private"] }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string();
        let mut win = f.ctx.state.db.get_note(&id).unwrap().unwrap().window;
        win.is_obscured = true;
        f.ctx.state.db.update_window_state(&id, &win).unwrap();

        assert_eq!(ok(&f, "search_notes", json!({ "query": "secret" }))["total"], json!(0));
        let by_title = ok(&f, "search_notes", json!({ "query": "diary" }));
        assert_eq!(by_title["total"], json!(1));
        assert_eq!(by_title["notes"][0]["hidden"], json!(true));
        assert!(by_title["notes"][0].get("snippet").is_none());
        assert_eq!(ok(&f, "search_notes", json!({ "query": "#priv" }))["total"], json!(1));
        // Listing shows it without text, too
        assert!(ok(&f, "search_notes", json!({}))["notes"][0].get("snippet").is_none());

        let read = ok(&f, "get_note", json!({ "note_id": id }));
        assert!(read["content_withheld"].is_string());
        assert!(read["tabs"][0].get("markdown").is_none());

        // Only when asked
        let asked = ok(&f, "search_notes", json!({ "query": "secret", "include_hidden_content": true }));
        assert_eq!(asked["total"], json!(1));
        assert_eq!(asked["notes"][0]["snippet"], json!("secret plans"));
        let revealed = ok(&f, "get_note", json!({ "note_id": id, "include_hidden_content": true }));
        assert_eq!(revealed["tabs"][0]["markdown"], json!("secret plans"));
    }

    #[test]
    fn search_filters_by_section_and_tag() {
        let f = fixture();
        let a = ok(&f, "create_note", json!({ "title": "Alpha", "tags": ["work"] }))["id"].clone();
        let b = new_note(&f, "Beta", "");
        ok(&f, "archive_note", json!({ "note_id": b }));

        assert_eq!(ok(&f, "search_notes", json!({}))["total"], json!(1));
        assert_eq!(ok(&f, "search_notes", json!({ "section": "archived" }))["notes"][0]["id"], json!(b));
        assert_eq!(ok(&f, "search_notes", json!({ "section": "all" }))["total"], json!(2));
        assert_eq!(ok(&f, "search_notes", json!({ "tag": "#WORK" }))["notes"][0]["id"], a);
        assert!(err(&f, "search_notes", json!({ "section": "bin" })).contains("section"));

        let unarchived = ok(&f, "archive_note", json!({ "note_id": b, "archived": false }));
        assert_eq!(unarchived["section"], json!("active"));
    }

    #[test]
    fn bulk_changes_take_a_backup_first_and_report_each_note() {
        let f = fixture();
        let a = new_note(&f, "A", "");
        let b = new_note(&f, "B", "");
        let c = new_note(&f, "C", "");
        ok(&f, "trash_note", json!({ "note_id": c }));

        let result = ok(&f, "bulk_update_notes", json!({ "note_ids": [a, b, c], "action": "archive" }));
        assert_eq!(result["changed"], json!([a, b]));
        assert_eq!(result["skipped"][0]["id"], json!(c));
        assert_eq!(backup_names(&f, "safety"), vec![result["backup"].as_str().unwrap().to_string()]);
        assert!(f.ctx.state.db.get_note(&a).unwrap().unwrap().is_archived);

        let tagged = ok(&f, "bulk_update_notes", json!({ "note_ids": [a, b], "action": "add_tags", "tags": ["x", "y"] }));
        assert_eq!(tagged["changed"], json!([a, b]));
        ok(&f, "bulk_update_notes", json!({ "note_ids": [a], "action": "remove_tags", "tags": ["#X"] }));
        assert_eq!(f.ctx.state.db.get_note(&a).unwrap().unwrap().tags, vec!["y".to_string()]);

        ok(&f, "bulk_update_notes", json!({ "note_ids": [a, b], "action": "set_color", "color": "rose" }));
        assert_eq!(f.ctx.state.db.get_note(&b).unwrap().unwrap().color, "rose");

        assert!(err(&f, "bulk_update_notes", json!({ "note_ids": [a, "missing"], "action": "trash" })).contains("missing"));
        assert!(err(&f, "bulk_update_notes", json!({ "note_ids": [a], "action": "add_tags" })).contains("needs"));
        assert!(err(&f, "bulk_update_notes", json!({ "note_ids": [a], "action": "explode" })).contains("Unknown action"));
        assert!(f.ctx.state.db.get_note(&a).unwrap().unwrap().deleted_at.is_none());
    }

    #[test]
    fn bulk_edits_skip_notes_in_the_trash() {
        let f = fixture();
        let a = new_note(&f, "A", "");
        let b = new_note(&f, "B", "");
        ok(&f, "trash_note", json!({ "note_id": b }));
        for (action, extra) in [
            ("add_tags", json!({ "tags": ["x"] })),
            ("set_color", json!({ "color": "rose" })),
        ] {
            let mut args = json!({ "note_ids": [a, b], "action": action });
            args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let out = ok(&f, "bulk_update_notes", args);
            assert_eq!(out["changed"], json!([a]), "{action}");
            assert_eq!(out["skipped"][0]["reason"], json!("in the trash"), "{action}");
        }
        let trashed = f.ctx.state.db.get_note(&b).unwrap().unwrap();
        assert!(trashed.tags.is_empty());
        assert_ne!(trashed.color, "rose");
    }

    #[test]
    fn appending_adds_to_the_text_stored_at_that_moment() {
        let f = fixture();
        let id = new_note(&f, "Log", "first");
        let tab = f.ctx.state.db.get_note(&id).unwrap().unwrap().active_tab_id;
        // Another client appends between this call's read and its write: simulated by
        // writing before the call and checking that the call builds on the stored text
        f.ctx
            .state
            .db
            .update_tab_content(&id, &tab, None, "<p>first</p><p>second</p>", "first\nsecond", &utc_now_iso())
            .unwrap();
        ok(&f, "append_to_note", json!({ "note_id": id, "content": "third" }));
        let after = f.ctx.state.db.get_note(&id).unwrap().unwrap();
        assert_eq!(after.tabs[0].content, "<p>first</p><p>second</p><p>third</p>");
        assert_eq!(after.tabs[0].plain_text, "first\nsecond\nthird");
    }

    #[test]
    fn tags_the_app_would_drop_are_refused_or_reported() {
        let f = fixture();
        let nine: Vec<String> = (1..=9).map(|n| format!("t{n}")).collect();
        let id = ok(&f, "create_note", json!({ "title": "Tagged", "tags": nine }))["id"]
            .as_str()
            .unwrap()
            .to_string();

        // One more fits, the second one does not: the note is changed and the rest reported
        let out = ok(&f, "bulk_update_notes", json!({ "note_ids": [id], "action": "add_tags", "tags": ["urgent", "q4"] }));
        assert_eq!(out["changed"], json!([id]));
        assert_eq!(out["not_added"][0]["tags"], json!(["q4"]));
        assert_eq!(f.ctx.state.db.get_note(&id).unwrap().unwrap().tags.len(), 10);

        // A full note changes nothing and says why
        let out = ok(&f, "bulk_update_notes", json!({ "note_ids": [id], "action": "add_tags", "tags": ["more"] }));
        assert_eq!(out["changed"], json!([]));
        assert!(out["skipped"][0]["reason"].as_str().unwrap().contains("10 tags"), "{out}");

        let eleven: Vec<String> = (1..=11).map(|n| format!("t{n}")).collect();
        assert!(err(&f, "update_note", json!({ "note_id": id, "tags": eleven })).contains("at most 10"));
        let long = "x".repeat(29);
        assert!(err(&f, "create_note", json!({ "tags": [long] })).contains("28 characters"));
    }

    #[test]
    fn reminders_take_iso_times_or_local_times_and_clear_with_null() {
        let f = fixture();
        let id = new_note(&f, "Call", "");
        let set = ok(&f, "set_reminder", json!({ "note_id": id, "reminder_at": "2026-12-10T09:00:00+03:00" }));
        assert_eq!(set["reminder_at"], json!("2026-12-10T06:00:00.000Z"));
        assert!(set["reminder_local"].is_string());

        let local = ok(&f, "set_reminder", json!({ "note_id": id, "reminder_at": "2026-12-11T08:30" }));
        let expected = Local
            .from_local_datetime(&NaiveDateTime::parse_from_str("2026-12-11T08:30", "%Y-%m-%dT%H:%M").unwrap())
            .earliest()
            .unwrap()
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        assert_eq!(local["reminder_at"], json!(expected));

        let cleared = ok(&f, "set_reminder", json!({ "note_id": id, "reminder_at": null }));
        assert_eq!(cleared["reminder_at"], json!(null));
        assert!(err(&f, "set_reminder", json!({ "note_id": id, "reminder_at": "tomorrow" })).contains("Cannot read"));
        assert!(err(&f, "set_reminder", json!({ "note_id": id })).contains("required"));
    }

    #[test]
    fn very_long_content_is_refused() {
        let f = fixture();
        let long = "a".repeat(MAX_MARKDOWN_BYTES + 1);
        assert!(err(&f, "create_note", json!({ "content": long })).contains("too long"));
    }
}
