use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{
    build_note_preview, canonicalize_tags, count_checklist_progress, fold_for_match, normalize_iso,
    normalize_tags_for_locale, DockSide, DockedTab, NoteRecord, NoteSummary, NoteTab,
    NoteTabSummary, NoteWindowState, WindowBounds,
};

/// The note-level fields `Database::update_note_state` can change; `None` keeps a field.
#[derive(Default)]
pub struct NoteStateChange<'a> {
    pub is_archived: Option<bool>,
    /// `Some(None)` takes the note out of the trash, `Some(Some(at))` moves it there.
    pub deleted_at: Option<Option<&'a str>>,
    pub color: Option<&'a str>,
    /// Marks the note's window closed (archived and trashed notes have none).
    pub close_window: bool,
}

pub struct Database {
    conn: Mutex<Connection>,
    /// `false` when this SQLite build has no FTS5: search then falls back to a LIKE scan.
    fts_available: bool,
}

/// Lower-cases text in SQL the way `fold_for_match` does for Turkish and English: I/İ/ı all
/// become "i" and the other Turkish capitals are lowered by hand, because SQLite's `lower()`
/// and `LIKE` only fold ASCII. `{x}` is replaced with the expression to fold.
const SQL_FOLD: &str = "lower(replace(replace(replace(replace(replace(replace(replace(replace({x}, 'İ', 'i'), 'I', 'i'), 'ı', 'i'), 'Ç', 'ç'), 'Ğ', 'ğ'), 'Ö', 'ö'), 'Ş', 'ş'), 'Ü', 'ü'))";

/// Bumped whenever the index text or its triggers change: the index is then rebuilt.
const FTS_VERSION: &str = "2";
const FTS_TRIGGERS: [&str; 6] = [
    "notes_fts_ai",
    "notes_fts_au",
    "notes_fts_ad",
    "note_tabs_fts_ai",
    "note_tabs_fts_au",
    "note_tabs_fts_ad",
];

/// Everything searchable about one note, as one string: title, tags and every tab.
const SQL_SEARCH_TEXT: &str = "n.title || ' ' || n.tags || ' ' || COALESCE((SELECT group_concat(t.title || ' ' || t.plain_text, ' ') FROM note_tabs t WHERE t.note_id = n.id), '')";

/// Max characters of each tab's plain text sent with note summaries: enough for previews,
/// while full-text search now runs in the backend instead of over the whole text in the UI.
const SUMMARY_PREVIEW_CHARS: usize = 400;

fn fts_row_sql(note_filter: &str) -> String {
    format!(
        "INSERT INTO notes_fts(rowid, content) SELECT n.rowid, {} FROM notes n WHERE {note_filter};",
        SQL_FOLD.replace("{x}", SQL_SEARCH_TEXT)
    )
}

/// Creates the FTS5 index (trigram tokenizer: substring matching like the old UI search)
/// and the triggers that keep it in step with notes and tabs. Returns `false` if FTS5 is
/// unavailable, in which case search uses the LIKE fallback.
fn setup_full_text_search(conn: &Connection) -> bool {
    let created = conn
        .execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(content, tokenize = 'trigram');",
        )
        .is_ok();
    if !created {
        return false;
    }

    // An index built by an older version: replace its triggers and rebuild it below
    let version: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'fts_version'",
            [],
            |r| r.get(0),
        )
        .ok();
    let outdated = version.as_deref() != Some(FTS_VERSION);
    if outdated {
        for trigger in FTS_TRIGGERS {
            let _ = conn.execute_batch(&format!("DROP TRIGGER IF EXISTS {trigger};"));
        }
    }

    let refresh_new = format!(
        "DELETE FROM notes_fts WHERE rowid = new.rowid; {}",
        fts_row_sql("n.rowid = new.rowid")
    );
    let refresh_tab = |which: &str| {
        format!(
            "DELETE FROM notes_fts WHERE rowid = (SELECT rowid FROM notes WHERE id = {which}.note_id); {}",
            fts_row_sql(&format!("n.id = {which}.note_id"))
        )
    };
    let triggers = format!(
        "
        CREATE TRIGGER IF NOT EXISTS notes_fts_ai AFTER INSERT ON notes BEGIN {refresh_new} END;
        CREATE TRIGGER IF NOT EXISTS notes_fts_au AFTER UPDATE OF title, tags ON notes BEGIN {refresh_new} END;
        CREATE TRIGGER IF NOT EXISTS notes_fts_ad AFTER DELETE ON notes BEGIN
            DELETE FROM notes_fts WHERE rowid = old.rowid;
        END;
        CREATE TRIGGER IF NOT EXISTS note_tabs_fts_ai AFTER INSERT ON note_tabs BEGIN {tab_new} END;
        CREATE TRIGGER IF NOT EXISTS note_tabs_fts_au AFTER UPDATE OF title, plain_text, note_id ON note_tabs BEGIN {tab_old} {tab_new} END;
        CREATE TRIGGER IF NOT EXISTS note_tabs_fts_ad AFTER DELETE ON note_tabs BEGIN {tab_old} END;
        ",
        tab_new = refresh_tab("new"),
        tab_old = refresh_tab("old"),
    );
    if conn.execute_batch(&triggers).is_err() {
        return false;
    }

    // First run (or an index out of step after a crash): rebuild it from the tables
    let counts: rusqlite::Result<(i64, i64)> = conn.query_row(
        "SELECT (SELECT count(*) FROM notes), (SELECT count(*) FROM notes_fts)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    );
    let needs_rebuild = outdated || counts.map_or(true, |(notes, indexed)| notes != indexed);
    if needs_rebuild {
        let rebuild = format!("DELETE FROM notes_fts; {}", fts_row_sql("1"));
        if conn.execute_batch(&rebuild).is_err() {
            return false;
        }
    }
    if outdated {
        let _ = conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('fts_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![FTS_VERSION],
        );
    }
    true
}

fn truncate_chars(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((byte_idx, _)) => text[..byte_idx].to_string(),
        None => text,
    }
}

/// Escapes LIKE wildcards with `!` (used as `ESCAPE '!'` in the queries).
fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    for ch in input.chars() {
        if matches!(ch, '%' | '_' | '!') {
            out.push('!');
        }
        out.push(ch);
    }
    out
}

impl Database {
    pub fn init(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create database directory: {e}"))?;
        }

        let conn = Connection::open(path)
            .map_err(|e| format!("Failed to open SQLite connection: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                title_color TEXT,
                color TEXT NOT NULL DEFAULT 'amber',
                tags TEXT NOT NULL DEFAULT '[]',
                is_archived INTEGER NOT NULL DEFAULT 0,
                deleted_at TEXT,
                reminder_at TEXT,
                reminder_notified INTEGER NOT NULL DEFAULT 0,
                active_tab_id TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS note_tabs (
                id TEXT PRIMARY KEY,
                note_id TEXT NOT NULL,
                title TEXT NOT NULL DEFAULT 'Sayfa 1',
                content TEXT NOT NULL DEFAULT '',
                plain_text TEXT NOT NULL DEFAULT '',
                position INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL,
                FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_note_tabs_note_id
                ON note_tabs(note_id, position);

            CREATE TABLE IF NOT EXISTS note_windows (
                note_id TEXT PRIMARY KEY,
                x REAL NOT NULL DEFAULT 120.0,
                y REAL NOT NULL DEFAULT 100.0,
                width REAL NOT NULL DEFAULT 330.0,
                height REAL NOT NULL DEFAULT 360.0,
                is_pinned INTEGER NOT NULL DEFAULT 0,
                is_open INTEGER NOT NULL DEFAULT 1,
                is_collapsed INTEGER NOT NULL DEFAULT 0,
                is_locked INTEGER NOT NULL DEFAULT 0,
                keep_open INTEGER NOT NULL DEFAULT 0,
                is_obscured INTEGER NOT NULL DEFAULT 0,
                dock_side TEXT,
                opacity REAL NOT NULL DEFAULT 0.92,
                font_scale REAL NOT NULL DEFAULT 1.0,
                pre_collapse_height REAL,
                pre_dock_x REAL,
                pre_dock_y REAL,
                pre_dock_width REAL,
                pre_dock_height REAL,
                FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            -- Each note as it was at the last GitHub sync: its repo JSON and that file's
            -- blob id. Kept when the note is deleted here (that is how the deletion is
            -- noticed and carried over), so no foreign key.
            CREATE TABLE IF NOT EXISTS sync_base (
                note_id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                blob_sha TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Failed to create SQLite schema: {e}"))?;

        // Safe migrations for databases created before newer columns were added
        let _ = conn.execute("ALTER TABLE notes ADD COLUMN title_color TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE notes ADD COLUMN tags TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE note_windows ADD COLUMN keep_open INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE note_windows ADD COLUMN is_obscured INTEGER NOT NULL DEFAULT 0",
            [],
        );

        let fts_available = setup_full_text_search(&conn);

        Ok(Self {
            conn: Mutex::new(conn),
            fts_available,
        })
    }

    /// The connection, even after a panic elsewhere poisoned the lock: every write runs in a
    /// transaction or a single statement, so a panic cannot leave half a change behind, and
    /// one failed call must not break every call after it (the MCP server keeps running).
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Changes only the note-level fields in `change`. Unlike `upsert_note` it never rewrites
    /// the tabs or the window, so a save the note's window makes at the same moment (from this
    /// process or another one) is never replaced by an older copy.
    pub fn update_note_state(
        &self,
        note_id: &str,
        change: &NoteStateChange<'_>,
        updated_at: &str,
    ) -> Result<(), String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let rows = tx
            .execute(
                "UPDATE notes SET
                    is_archived = COALESCE(?1, is_archived),
                    deleted_at = CASE WHEN ?2 THEN ?3 ELSE deleted_at END,
                    color = COALESCE(?4, color),
                    updated_at = ?5
                 WHERE id = ?6",
                params![
                    change.is_archived.map(i32::from),
                    change.deleted_at.is_some() as i32,
                    change.deleted_at.flatten(),
                    change.color,
                    updated_at,
                    note_id,
                ],
            )
            .map_err(|e| e.to_string())?;
        if rows == 0 {
            return Err("Note not found".to_string());
        }
        if change.close_window {
            tx.execute(
                "UPDATE note_windows SET is_open = 0 WHERE note_id = ?1",
                params![note_id],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /// Adds an empty tab after a note's last one without rewriting the other tabs. Returns
    /// `Ok(false)` when the note already has `max_tabs` tabs; `make_active` switches to it.
    pub fn append_tab(
        &self,
        note_id: &str,
        tab_id: &str,
        title: &str,
        max_tabs: usize,
        make_active: bool,
        updated_at: &str,
    ) -> Result<bool, String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM notes WHERE id = ?1)",
                params![note_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !exists {
            return Err("Note not found".to_string());
        }
        let (count, next_pos): (i64, i64) = tx
            .query_row(
                "SELECT COUNT(*), COALESCE(MAX(position) + 1, 0) FROM note_tabs WHERE note_id = ?1",
                params![note_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        if count as usize >= max_tabs {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO note_tabs (id, note_id, title, content, plain_text, position, updated_at)
             VALUES (?1, ?2, ?3, '', '', ?4, ?5)",
            params![tab_id, note_id, title, next_pos, updated_at],
        )
        .map_err(|e| e.to_string())?;
        let touched = if make_active {
            tx.execute(
                "UPDATE notes SET active_tab_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![tab_id, updated_at, note_id],
            )
        } else {
            tx.execute(
                "UPDATE notes SET updated_at = ?1 WHERE id = ?2",
                params![updated_at, note_id],
            )
        };
        touched.map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Ids of notes whose title, tags or any tab contains `query` (case-insensitive,
    /// I/İ/ı/i-insensitive, substring match). Archived and trashed notes are included;
    /// the caller filters by section.
    pub fn search_note_ids(&self, query: &str) -> Result<Vec<String>, String> {
        let folded = fold_for_match(query.trim().trim_start_matches('#').trim());
        if folded.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock();
        let like = format!("%{}%", escape_like(&folded));

        let (sql, param) = if self.fts_available && folded.chars().count() >= 3 {
            (
                "SELECT n.id FROM notes_fts JOIN notes n ON n.rowid = notes_fts.rowid WHERE notes_fts MATCH ?1"
                    .to_string(),
                format!("\"{}\"", folded.replace('"', "\"\"")),
            )
        } else if self.fts_available {
            // Trigram MATCH needs 3+ characters; shorter queries scan the index text instead
            (
                "SELECT n.id FROM notes_fts JOIN notes n ON n.rowid = notes_fts.rowid WHERE notes_fts.content LIKE ?1 ESCAPE '!'"
                    .to_string(),
                like,
            )
        } else {
            (
                format!(
                    "SELECT n.id FROM notes n WHERE {} LIKE ?1 ESCAPE '!'",
                    SQL_FOLD.replace("{x}", SQL_SEARCH_TEXT)
                ),
                like,
            )
        };

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map(params![param], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(ids)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_app_locale(&self) -> String {
        self.get_setting("app_locale")
            .ok()
            .flatten()
            .filter(|s| matches!(s.as_str(), "tr" | "en"))
            .unwrap_or_else(|| "tr".to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn count_notes(&self) -> Result<i64, String> {
        let conn = self.lock();
        conn.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn upsert_note(&self, note: &NoteRecord) -> Result<(), String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        Self::upsert_note_in_tx(&tx, note, false)?;
        tx.commit().map_err(|e| e.to_string())
    }

    fn upsert_note_in_tx(
        tx: &rusqlite::Transaction<'_>,
        note: &NoteRecord,
        allow_reset_notified: bool,
    ) -> Result<(), String> {
        // Protect reminder_notified from stale concurrent writes unless reminder_at actually changed
        let notified_expr = if allow_reset_notified {
            "excluded.reminder_notified"
        } else {
            "CASE WHEN notes.reminder_at IS excluded.reminder_at THEN MAX(notes.reminder_notified, excluded.reminder_notified) ELSE excluded.reminder_notified END"
        };

        let tags_json =
            serde_json::to_string(&note.tags).unwrap_or_else(|_| "[]".to_string());

        let sql = format!(
            "
            INSERT INTO notes (
                id, title, title_color, color, tags, is_archived, deleted_at,
                reminder_at, reminder_notified, active_tab_id,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                title_color = excluded.title_color,
                color = excluded.color,
                tags = excluded.tags,
                is_archived = excluded.is_archived,
                deleted_at = excluded.deleted_at,
                reminder_at = excluded.reminder_at,
                reminder_notified = {notified_expr},
                active_tab_id = excluded.active_tab_id,
                updated_at = excluded.updated_at
            "
        );

        tx.execute(
            &sql,
            params![
                note.id,
                note.title,
                note.title_color,
                note.color,
                tags_json,
                note.is_archived as i32,
                note.deleted_at,
                note.reminder_at,
                note.reminder_notified as i32,
                note.active_tab_id,
                note.created_at,
                note.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;

        tx.execute("DELETE FROM note_tabs WHERE note_id = ?1", params![note.id])
            .map_err(|e| e.to_string())?;

        for tab in &note.tabs {
            tx.execute(
                "
                INSERT INTO note_tabs (
                    id, note_id, title, content, plain_text, position, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ",
                params![
                    tab.id,
                    note.id,
                    tab.title,
                    tab.content,
                    tab.plain_text,
                    tab.position,
                    tab.updated_at,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        let w = &note.window;
        let (pdx, pdy, pdw, pdh) = match w.pre_dock_bounds {
            Some(b) => (Some(b.x), Some(b.y), Some(b.width), Some(b.height)),
            None => (None, None, None, None),
        };

        tx.execute(
            "
            INSERT INTO note_windows (
                note_id, x, y, width, height,
                is_pinned, is_open, is_collapsed, is_locked,
                dock_side, opacity, font_scale,
                pre_collapse_height, pre_dock_x, pre_dock_y, pre_dock_width, pre_dock_height,
                keep_open, is_obscured
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
            ON CONFLICT(note_id) DO UPDATE SET
                x = excluded.x,
                y = excluded.y,
                width = excluded.width,
                height = excluded.height,
                is_pinned = excluded.is_pinned,
                is_open = excluded.is_open,
                is_collapsed = excluded.is_collapsed,
                is_locked = excluded.is_locked,
                dock_side = excluded.dock_side,
                opacity = excluded.opacity,
                font_scale = excluded.font_scale,
                pre_collapse_height = excluded.pre_collapse_height,
                pre_dock_x = excluded.pre_dock_x,
                pre_dock_y = excluded.pre_dock_y,
                pre_dock_width = excluded.pre_dock_width,
                pre_dock_height = excluded.pre_dock_height,
                keep_open = excluded.keep_open,
                is_obscured = excluded.is_obscured
            ",
            params![
                note.id,
                w.x,
                w.y,
                w.width,
                w.height,
                w.is_pinned as i32,
                w.is_open as i32,
                w.is_collapsed as i32,
                w.is_locked as i32,
                w.dock_side.map(|s| s.as_str()),
                w.opacity,
                w.font_scale,
                w.pre_collapse_height,
                pdx,
                pdy,
                pdw,
                pdh,
                w.keep_open as i32,
                w.is_obscured as i32,
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Targeted update for tab content & optional note title inside a single transaction.
    /// Returns an error if `tab_id` does not exist for `note_id` (never overwrites another tab)
    /// and never touches `reminder_notified` or window geometry.
    pub fn update_tab_content(
        &self,
        note_id: &str,
        tab_id: &str,
        note_title: Option<&str>,
        content: &str,
        plain_text: &str,
        updated_at: &str,
    ) -> Result<(), String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let rows = tx
            .execute(
                "UPDATE note_tabs SET content = ?1, plain_text = ?2, updated_at = ?3
                 WHERE id = ?4 AND note_id = ?5",
                params![content, plain_text, updated_at, tab_id, note_id],
            )
            .map_err(|e| e.to_string())?;

        if rows == 0 {
            return Err("Tab not found".to_string());
        }

        if let Some(title) = note_title {
            tx.execute(
                "UPDATE notes SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![title, updated_at, note_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            tx.execute(
                "UPDATE notes SET updated_at = ?1 WHERE id = ?2",
                params![updated_at, note_id],
            )
            .map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())
    }

    pub fn update_note_tags(
        &self,
        note_id: &str,
        tags: &[String],
        updated_at: &str,
    ) -> Result<(), String> {
        let tags_json = serde_json::to_string(tags).map_err(|e| e.to_string())?;
        let conn = self.lock();
        let rows = conn
            .execute(
                "UPDATE notes SET tags = ?1, updated_at = ?2 WHERE id = ?3",
                params![tags_json, updated_at, note_id],
            )
            .map_err(|e| e.to_string())?;
        if rows == 0 {
            return Err("Note not found".to_string());
        }
        Ok(())
    }

    /// Lightweight query returning deduplicated, sorted tags across all non-deleted notes
    /// without reading note tab bodies.
    pub fn list_tags(&self) -> Result<Vec<String>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT tags FROM notes WHERE deleted_at IS NULL AND tags != '[]'")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;

        // Keyed by the folded form so spellings that differ only by I/ı/İ/i casing
        // (e.g. saved under different UI locales) show up as one tag.
        let mut by_fold = std::collections::BTreeMap::new();
        for row in rows {
            if let Ok(raw) = row {
                if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
                    for tag in parsed {
                        if !tag.is_empty() {
                            by_fold.entry(fold_for_match(&tag)).or_insert(tag);
                        }
                    }
                }
            }
        }
        Ok(by_fold.into_values().collect())
    }

    /// Normalizes user/import tags for the active locale, then reuses the spelling of any
    /// existing tag that folds to the same key so one word never becomes two tags.
    pub fn normalize_tags(&self, raw: Vec<String>) -> Vec<String> {
        let normalized = normalize_tags_for_locale(raw, &self.get_app_locale());
        let known = self.list_tags().unwrap_or_default();
        canonicalize_tags(normalized, &known)
    }

    /// Returns the raw HTML `content` of every tab across all notes (active, archived, and trashed)
    /// so attachment garbage collection never deletes an image still referenced anywhere in the DB.
    pub fn list_all_tab_contents(&self) -> Result<Vec<String>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT content FROM note_tabs WHERE content != ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut contents = Vec::new();
        for row in rows {
            contents.push(row.map_err(|e| e.to_string())?);
        }
        Ok(contents)
    }

    pub fn set_note_reminder(
        &self,
        note_id: &str,
        reminder_at: Option<&str>,
        updated_at: &str,
    ) -> Result<(), String> {
        let conn = self.lock();
        let rows = conn
            .execute(
                "UPDATE notes SET reminder_at = ?1, reminder_notified = 0, updated_at = ?2 WHERE id = ?3",
                params![reminder_at, updated_at, note_id],
            )
            .map_err(|e| e.to_string())?;
        if rows == 0 {
            return Err("Note not found".to_string());
        }
        Ok(())
    }

    /// Transactional, non-destructive JSON import:
    /// - Inserts missing notes with `is_open = false`
    /// - For existing notes, only applies the imported record if `imported.updated_at > local.updated_at`,
    ///   and preserves local window state (coordinates, open status, pin, dock, opacity).
    /// Returns the list of newly inserted or updated notes.
    pub fn import_notes_safe(&self, imported: Vec<NoteRecord>) -> Result<Vec<NoteRecord>, String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut applied_ids: Vec<String> = Vec::new();

        for mut incoming in imported {
            incoming.updated_at = normalize_iso(&incoming.updated_at);
            incoming.created_at = normalize_iso(&incoming.created_at);
            incoming.reminder_at = incoming.reminder_at.as_deref().map(normalize_iso);
            incoming.deleted_at = incoming.deleted_at.as_deref().map(normalize_iso);

            let existing_updated: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM notes WHERE id = ?1",
                    params![incoming.id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;

            if let Some(local_ts) = existing_updated {
                let local_norm = normalize_iso(&local_ts);
                // Keep newer (or equal) local note intact — never overwrite newer edits or un-trash
                if local_norm >= incoming.updated_at {
                    continue;
                }

                // Preserve existing local window state (open status, coordinates, pin, dock)
                let local_win: Option<NoteWindowState> = tx
                    .query_row(
                        "
                        SELECT
                            x, y, width, height,
                            is_pinned, is_open, is_collapsed, is_locked,
                            dock_side, opacity, font_scale,
                            pre_collapse_height,
                            pre_dock_x, pre_dock_y, pre_dock_width, pre_dock_height,
                            keep_open, is_obscured
                        FROM note_windows WHERE note_id = ?1
                        ",
                        params![incoming.id],
                        |r| Ok(Self::map_window_row(r, 0)),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;

                if let Some(mut win) = local_win {
                    if incoming.is_archived || incoming.deleted_at.is_some() {
                        win.is_open = false;
                    }
                    incoming.window = win;
                }
            } else {
                incoming.window.is_open = false;
            }

            Self::upsert_note_in_tx(&tx, &incoming, true)?;
            applied_ids.push(incoming.id.clone());
        }

        tx.commit().map_err(|e| e.to_string())?;
        drop(conn);

        let mut applied_notes = Vec::with_capacity(applied_ids.len());
        for id in applied_ids {
            if let Some(note) = self.get_note(&id)? {
                applied_notes.push(note);
            }
        }
        Ok(applied_notes)
    }

    /// Docked notes that show an edge tab: open, not archived, not in the trash.
    /// A light query (no tab contents): the rails re-read it after every note change.
    pub fn list_docked_tabs(&self) -> Result<Vec<DockedTab>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT n.id, n.title, n.color, w.dock_side, w.x, w.y, w.opacity,
                        (n.reminder_at IS NOT NULL AND n.reminder_notified = 0)
                 FROM notes n JOIN note_windows w ON w.note_id = n.id
                 WHERE w.dock_side IS NOT NULL AND w.is_open = 1
                   AND n.is_archived = 0 AND n.deleted_at IS NULL
                 ORDER BY w.y, n.id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, f64>(6)?,
                    r.get::<_, i64>(7)? != 0,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut tabs = Vec::new();
        for row in rows {
            let (id, title, color, side, x, y, opacity, has_reminder) =
                row.map_err(|e| e.to_string())?;
            if let Some(side) = DockSide::from_str(&side) {
                tabs.push(DockedTab {
                    id,
                    title,
                    color,
                    side,
                    x,
                    y,
                    opacity,
                    has_reminder,
                });
            }
        }
        Ok(tabs)
    }

    pub fn update_window_state(&self, note_id: &str, w: &NoteWindowState) -> Result<(), String> {
        let conn = self.lock();
        let (pdx, pdy, pdw, pdh) = match w.pre_dock_bounds {
            Some(b) => (Some(b.x), Some(b.y), Some(b.width), Some(b.height)),
            None => (None, None, None, None),
        };
        conn.execute(
            "
            UPDATE note_windows SET
                x = ?2, y = ?3, width = ?4, height = ?5,
                is_pinned = ?6, is_open = ?7, is_collapsed = ?8, is_locked = ?9,
                dock_side = ?10, opacity = ?11, font_scale = ?12,
                pre_collapse_height = ?13,
                pre_dock_x = ?14, pre_dock_y = ?15, pre_dock_width = ?16, pre_dock_height = ?17,
                keep_open = ?18, is_obscured = ?19
            WHERE note_id = ?1
            ",
            params![
                note_id,
                w.x,
                w.y,
                w.width,
                w.height,
                w.is_pinned as i32,
                w.is_open as i32,
                w.is_collapsed as i32,
                w.is_locked as i32,
                w.dock_side.map(|s| s.as_str()),
                w.opacity,
                w.font_scale,
                w.pre_collapse_height,
                pdx,
                pdy,
                pdw,
                pdh,
                w.keep_open as i32,
                w.is_obscured as i32,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Lightweight geometry flush that avoids reading note bodies/tabs.
    /// Position is persisted when provided; size checks only `dock_side` and `is_collapsed`:
    /// - undocked & expanded: writes width + height
    /// - collapsed or docked: ignores size writes (the compact pill / edge tab size must not
    ///   overwrite the note's expanded width and height)
    pub fn flush_window_geometry(
        &self,
        note_id: &str,
        pos: Option<(f64, f64)>,
        size: Option<(f64, f64)>,
    ) -> Result<(), String> {
        let conn = self.lock();
        if let Some((x, y)) = pos {
            // A docked note's x/y is its tab's place on the edge, set only by docking and by
            // dragging the tab. Its window can still be moved while it waits hidden, or Windows
            // moves it when the screens change; a free note's drag position can also come due
            // just after it docked. Saving any of those moved its tab along the edge, often to
            // the screen's far end.
            conn.execute(
                "UPDATE note_windows SET x = ?2, y = ?3 WHERE note_id = ?1 AND dock_side IS NULL",
                params![note_id, x, y],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some((width, height)) = size {
            let flags: Option<(Option<String>, i32)> = conn
                .query_row(
                    "SELECT dock_side, is_collapsed FROM note_windows WHERE note_id = ?1",
                    params![note_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;

            if let Some((dock_raw, is_collapsed)) = flags {
                let dock_side = dock_raw.as_deref().and_then(DockSide::from_str);
                if dock_side.is_none() && is_collapsed == 0 {
                    conn.execute(
                        "UPDATE note_windows SET width = ?2, height = ?3 WHERE note_id = ?1",
                        params![note_id, width, height],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    }

    /// Saves the size a docked note was resized to while opened beside its edge. It is
    /// kept with its pre-dock bounds (the size it opens at and gets back when detached),
    /// or in width/height for a note docked before those were recorded.
    pub fn set_dock_open_size(&self, note_id: &str, width: f64, height: f64) -> Result<(), String> {
        let conn = self.lock();
        let changed = conn
            .execute(
                "UPDATE note_windows SET pre_dock_width = ?2, pre_dock_height = ?3
                 WHERE note_id = ?1 AND dock_side IS NOT NULL AND pre_dock_width IS NOT NULL",
                params![note_id, width, height],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            conn.execute(
                "UPDATE note_windows SET width = ?2, height = ?3
                 WHERE note_id = ?1 AND dock_side IS NOT NULL",
                params![note_id, width, height],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn set_window_open(&self, note_id: &str, is_open: bool) -> Result<(), String> {
        let conn = self.lock();
        conn.execute(
            "UPDATE note_windows SET is_open = ?2 WHERE note_id = ?1",
            params![note_id, is_open as i32],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_note(&self, id: &str) -> Result<Option<NoteRecord>, String> {
        let conn = self.lock();

        let row = conn
            .query_row(
                "
                SELECT
                    n.id, n.title, n.title_color, n.color, n.tags, n.is_archived, n.deleted_at,
                    n.reminder_at, n.reminder_notified, n.active_tab_id,
                    n.created_at, n.updated_at,
                    w.x, w.y, w.width, w.height,
                    w.is_pinned, w.is_open, w.is_collapsed, w.is_locked,
                    w.dock_side, w.opacity, w.font_scale,
                    w.pre_collapse_height,
                    w.pre_dock_x, w.pre_dock_y, w.pre_dock_width, w.pre_dock_height,
                    w.keep_open, w.is_obscured
                FROM notes n
                JOIN note_windows w ON w.note_id = n.id
                WHERE n.id = ?1
                ",
                params![id],
                |r| Ok(Self::map_note_row(r)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let Some(mut note) = row else {
            return Ok(None);
        };

        let mut stmt = conn
            .prepare(
                "
                SELECT id, note_id, title, content, plain_text, position, updated_at
                FROM note_tabs
                WHERE note_id = ?1
                ORDER BY position ASC
                ",
            )
            .map_err(|e| e.to_string())?;

        let tabs = stmt
            .query_map(params![id], |r| {
                Ok(NoteTab {
                    id: r.get(0)?,
                    note_id: r.get(1)?,
                    title: r.get(2)?,
                    content: r.get(3)?,
                    plain_text: r.get(4)?,
                    position: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        note.tabs = tabs;
        Ok(Some(note))
    }

    pub fn list_notes(&self) -> Result<Vec<NoteRecord>, String> {
        let conn = self.lock();

        let mut tabs_by_note: HashMap<String, Vec<NoteTab>> = HashMap::new();
        {
            let mut tab_stmt = conn
                .prepare(
                    "
                    SELECT id, note_id, title, content, plain_text, position, updated_at
                    FROM note_tabs
                    ORDER BY position ASC
                    ",
                )
                .map_err(|e| e.to_string())?;

            let rows = tab_stmt
                .query_map([], |r| {
                    Ok(NoteTab {
                        id: r.get(0)?,
                        note_id: r.get(1)?,
                        title: r.get(2)?,
                        content: r.get(3)?,
                        plain_text: r.get(4)?,
                        position: r.get(5)?,
                        updated_at: r.get(6)?,
                    })
                })
                .map_err(|e| e.to_string())?;

            for tab_res in rows {
                let tab = tab_res.map_err(|e| e.to_string())?;
                tabs_by_note
                    .entry(tab.note_id.clone())
                    .or_default()
                    .push(tab);
            }
        }

        let mut stmt = conn
            .prepare(
                "
                SELECT
                    n.id, n.title, n.title_color, n.color, n.tags, n.is_archived, n.deleted_at,
                    n.reminder_at, n.reminder_notified, n.active_tab_id,
                    n.created_at, n.updated_at,
                    w.x, w.y, w.width, w.height,
                    w.is_pinned, w.is_open, w.is_collapsed, w.is_locked,
                    w.dock_side, w.opacity, w.font_scale,
                    w.pre_collapse_height,
                    w.pre_dock_x, w.pre_dock_y, w.pre_dock_width, w.pre_dock_height,
                    w.keep_open, w.is_obscured
                FROM notes n
                JOIN note_windows w ON w.note_id = n.id
                ORDER BY n.updated_at DESC
                ",
            )
            .map_err(|e| e.to_string())?;

        let mut notes = stmt
            .query_map([], |r| Ok(Self::map_note_row(r)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        for note in &mut notes {
            note.tabs = tabs_by_note.remove(&note.id).unwrap_or_default();
        }

        Ok(notes)
    }

    /// Lightweight summary query for Hub and Command Palette: computes checklist counts
    /// in Rust from `note_tabs.content` and drops HTML bodies before crossing IPC.
    pub fn list_note_summaries(&self) -> Result<Vec<NoteSummary>, String> {
        let conn = self.lock();

        let mut tabs_by_note: HashMap<String, Vec<NoteTabSummary>> = HashMap::new();
        let mut checklist_by_note: HashMap<String, (usize, usize)> = HashMap::new();
        // Notes that already have a preview from a tab with text
        let mut previewed: HashSet<String> = HashSet::new();
        {
            let mut tab_stmt = conn
                .prepare(
                    "
                    SELECT t.id, t.note_id, t.title, t.content, t.plain_text,
                           COALESCE(t.id = n.active_tab_id, 0)
                    FROM note_tabs t
                    LEFT JOIN notes n ON n.id = t.note_id
                    ORDER BY t.position ASC
                    ",
                )
                .map_err(|e| e.to_string())?;

            let rows = tab_stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? != 0,
                    ))
                })
                .map_err(|e| e.to_string())?;

            for row in rows {
                let (id, note_id, title, content, plain_text, is_active) =
                    row.map_err(|e| e.to_string())?;
                let (done, total) = count_checklist_progress(&content);
                // A card shows the active tab, or the first tab with text when that one is
                // empty: only those get a preview
                let wants_preview = is_active
                    || (!previewed.contains(&note_id) && !plain_text.trim().is_empty());
                let preview = if wants_preview {
                    build_note_preview(&content)
                } else {
                    Vec::new()
                };
                if !preview.is_empty() {
                    previewed.insert(note_id.clone());
                }
                if total > 0 {
                    let entry = checklist_by_note.entry(note_id.clone()).or_insert((0, 0));
                    entry.0 += done;
                    entry.1 += total;
                }
                tabs_by_note
                    .entry(note_id)
                    .or_default()
                    .push(NoteTabSummary {
                        id,
                        title,
                        plain_text: truncate_chars(plain_text, SUMMARY_PREVIEW_CHARS),
                        preview,
                    });
            }
        }

        let mut stmt = conn
            .prepare(
                "
                SELECT
                    n.id, n.title, n.title_color, n.color, n.tags, n.is_archived, n.deleted_at,
                    n.reminder_at, n.reminder_notified, n.active_tab_id,
                    n.created_at, n.updated_at,
                    w.x, w.y, w.width, w.height,
                    w.is_pinned, w.is_open, w.is_collapsed, w.is_locked,
                    w.dock_side, w.opacity, w.font_scale,
                    w.pre_collapse_height,
                    w.pre_dock_x, w.pre_dock_y, w.pre_dock_width, w.pre_dock_height,
                    w.keep_open, w.is_obscured
                FROM notes n
                JOIN note_windows w ON w.note_id = n.id
                ORDER BY n.updated_at DESC
                ",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| Ok(Self::map_note_row(r)))
            .map_err(|e| e.to_string())?;

        let mut summaries = Vec::new();
        for row in rows {
            let note = row.map_err(|e| e.to_string())?;
            let tabs = tabs_by_note.remove(&note.id).unwrap_or_default();
            let tab_count = tabs.len();
            let (checklist_done, checklist_total) =
                checklist_by_note.remove(&note.id).unwrap_or((0, 0));
            summaries.push(NoteSummary {
                id: note.id,
                title: note.title,
                title_color: note.title_color,
                color: note.color,
                tags: note.tags,
                is_archived: note.is_archived,
                deleted_at: note.deleted_at,
                reminder_at: note.reminder_at,
                reminder_notified: note.reminder_notified,
                active_tab_id: note.active_tab_id,
                tab_count,
                tabs,
                checklist_done,
                checklist_total,
                created_at: note.created_at,
                updated_at: note.updated_at,
                window: note.window,
            });
        }

        Ok(summaries)
    }

    pub fn due_reminders(&self, now_iso: &str) -> Result<Vec<(String, String)>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "
                SELECT id, title
                FROM notes
                WHERE reminder_at IS NOT NULL
                  AND reminder_notified = 0
                  AND is_archived = 0
                  AND deleted_at IS NULL
                  AND reminder_at <= ?1
                ",
            )
            .map_err(|e| e.to_string())?;

        let list = stmt
            .query_map(params![now_iso], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        Ok(list)
    }

    /// When the next reminder comes due (the earliest one not yet shown), if any.
    pub fn next_reminder_at(&self) -> Result<Option<String>, String> {
        let conn = self.lock();
        conn.query_row(
            "
            SELECT MIN(reminder_at)
            FROM notes
            WHERE reminder_at IS NOT NULL
              AND reminder_notified = 0
              AND is_archived = 0
              AND deleted_at IS NULL
            ",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .map_err(|e| e.to_string())
    }

    pub fn mark_reminder_notified(&self, note_id: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute(
            "UPDATE notes SET reminder_notified = 1 WHERE id = ?1",
            params![note_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Every note's state at the last sync: id -> (repo JSON, blob id).
    pub fn sync_bases(&self) -> Result<HashMap<String, (String, String)>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT note_id, json, blob_sha FROM sync_base")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<HashMap<_, _>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(rows)
    }

    /// Records (or, with `None`, forgets) a note's state at this sync.
    pub fn set_sync_base(&self, note_id: &str, base: Option<(&str, &str)>) -> Result<(), String> {
        let conn = self.lock();
        match base {
            Some((json, blob_sha)) => conn.execute(
                "INSERT INTO sync_base (note_id, json, blob_sha) VALUES (?1, ?2, ?3)
                 ON CONFLICT(note_id) DO UPDATE SET json = excluded.json, blob_sha = excluded.blob_sha",
                params![note_id, json, blob_sha],
            ),
            None => conn.execute("DELETE FROM sync_base WHERE note_id = ?1", params![note_id]),
        }
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Hashes every value of the rows `sql` (one `?1` parameter) returns; the row count.
    fn hash_rows(
        conn: &Connection,
        sql: &str,
        id: &str,
        hasher: &mut std::collections::hash_map::DefaultHasher,
    ) -> Result<usize, String> {
        use std::hash::Hash;
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let columns = stmt.column_count();
        let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
        let mut count = 0;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            for column in 0..columns {
                let value: rusqlite::types::Value = row.get(column).map_err(|e| e.to_string())?;
                format!("{value:?}").hash(hasher);
            }
            count += 1;
        }
        Ok(count)
    }

    /// Everything stored about one note (its row, window and tabs) as one number: any
    /// write to the note changes it. `None`: no such note.
    fn note_fingerprint_in(conn: &Connection, id: &str) -> Result<Option<u64>, String> {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        if Self::hash_rows(conn, "SELECT * FROM notes WHERE id = ?1", id, &mut hasher)? == 0 {
            return Ok(None);
        }
        Self::hash_rows(conn, "SELECT * FROM note_windows WHERE note_id = ?1", id, &mut hasher)?;
        Self::hash_rows(
            conn,
            "SELECT * FROM note_tabs WHERE note_id = ?1 ORDER BY id",
            id,
            &mut hasher,
        )?;
        Ok(Some(hasher.finish()))
    }

    /// See `note_fingerprint_in`: taken before reading a note that may be replaced later.
    pub fn note_fingerprint(&self, id: &str) -> Result<Option<u64>, String> {
        let conn = self.lock();
        Self::note_fingerprint_in(&conn, id)
    }

    /// Writes `note` only if nothing was written to it since `fingerprint` was taken
    /// (`None`: it did not exist), checked and written in one go. `Ok(false)`: left alone.
    pub fn upsert_note_if_unchanged(
        &self,
        note: &NoteRecord,
        fingerprint: Option<u64>,
    ) -> Result<bool, String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        if Self::note_fingerprint_in(&tx, &note.id)? != fingerprint {
            return Ok(false);
        }
        Self::upsert_note_in_tx(&tx, note, false)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Deletes a note for good, only if nothing was written to it since `fingerprint`
    /// was taken. `Ok(false)`: left alone.
    pub fn delete_note_if_unchanged(&self, id: &str, fingerprint: u64) -> Result<bool, String> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        if Self::note_fingerprint_in(&tx, id)? != Some(fingerprint) {
            return Ok(false);
        }
        tx.execute("DELETE FROM notes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// The note a tab belongs to, if the tab exists.
    pub fn tab_note_id(&self, tab_id: &str) -> Result<Option<String>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT note_id FROM note_tabs WHERE id = ?1",
            params![tab_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    /// Forgets every sync state: the next sync treats the repo as new (a different repo
    /// was picked, or sync was signed out).
    pub fn clear_sync_bases(&self) -> Result<(), String> {
        let conn = self.lock();
        conn.execute("DELETE FROM sync_base", []).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_note_permanently(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute("DELETE FROM notes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn empty_trash(&self) -> Result<Vec<String>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id FROM notes WHERE deleted_at IS NOT NULL")
            .map_err(|e| e.to_string())?;

        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        conn.execute("DELETE FROM notes WHERE deleted_at IS NOT NULL", [])
            .map_err(|e| e.to_string())?;

        Ok(ids)
    }

    fn map_window_row(r: &rusqlite::Row<'_>, offset: usize) -> NoteWindowState {
        let dock_str: Option<String> = r.get(offset + 8).unwrap_or(None);
        let pdx: Option<f64> = r.get(offset + 12).unwrap_or(None);
        let pdy: Option<f64> = r.get(offset + 13).unwrap_or(None);
        let pdw: Option<f64> = r.get(offset + 14).unwrap_or(None);
        let pdh: Option<f64> = r.get(offset + 15).unwrap_or(None);

        let pre_dock_bounds = match (pdx, pdy, pdw, pdh) {
            (Some(x), Some(y), Some(width), Some(height)) => Some(WindowBounds {
                x,
                y,
                width,
                height,
            }),
            _ => None,
        };

        NoteWindowState {
            x: r.get(offset).unwrap_or(120.0),
            y: r.get(offset + 1).unwrap_or(100.0),
            width: r.get(offset + 2).unwrap_or(330.0),
            height: r.get(offset + 3).unwrap_or(360.0),
            is_pinned: r.get::<_, i32>(offset + 4).unwrap_or(0) != 0,
            is_open: r.get::<_, i32>(offset + 5).unwrap_or(1) != 0,
            is_collapsed: r.get::<_, i32>(offset + 6).unwrap_or(0) != 0,
            is_locked: r.get::<_, i32>(offset + 7).unwrap_or(0) != 0,
            keep_open: r.get::<_, i32>(offset + 16).unwrap_or(0) != 0,
            is_obscured: r.get::<_, i32>(offset + 17).unwrap_or(0) != 0,
            dock_side: dock_str.as_deref().and_then(DockSide::from_str),
            opacity: r.get(offset + 9).unwrap_or(0.92),
            font_scale: r.get(offset + 10).unwrap_or(1.0),
            pre_collapse_height: r.get(offset + 11).unwrap_or(None),
            pre_dock_bounds,
        }
    }

    fn map_note_row(r: &rusqlite::Row<'_>) -> NoteRecord {
        let tags_raw: String = r.get(4).unwrap_or_else(|_| "[]".to_string());
        let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();

        NoteRecord {
            id: r.get(0).unwrap_or_default(),
            title: r.get(1).unwrap_or_default(),
            title_color: r.get(2).unwrap_or(None),
            color: r.get(3).unwrap_or_else(|_| "amber".to_string()),
            tags,
            is_archived: r.get::<_, i32>(5).unwrap_or(0) != 0,
            deleted_at: r.get(6).unwrap_or(None),
            reminder_at: r.get(7).unwrap_or(None),
            reminder_notified: r.get::<_, i32>(8).unwrap_or(0) != 0,
            active_tab_id: r.get(9).unwrap_or_default(),
            tabs: Vec::new(),
            created_at: r.get(10).unwrap_or_default(),
            updated_at: r.get(11).unwrap_or_default(),
            window: Self::map_window_row(r, 12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{utc_now_iso, PreviewKind};
    use uuid::Uuid;

    fn temp_db_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("stash-db-test-{}.sqlite", Uuid::new_v4()))
    }

    fn sample_note(id: &str, title: &str, updated_at: &str) -> NoteRecord {
        let tab1 = NoteTab {
            id: format!("{id}-t1"),
            note_id: id.to_string(),
            title: "Sayfa 1".to_string(),
            content: "<p>Merhaba</p>".to_string(),
            plain_text: "Merhaba".to_string(),
            position: 0,
            updated_at: updated_at.to_string(),
        };
        let tab2 = NoteTab {
            id: format!("{id}-t2"),
            note_id: id.to_string(),
            title: "Sayfa 2".to_string(),
            content: "<p>Detay</p>".to_string(),
            plain_text: "Detay".to_string(),
            position: 1,
            updated_at: updated_at.to_string(),
        };
        NoteRecord {
            id: id.to_string(),
            title: title.to_string(),
            title_color: Some("#2563EB".to_string()),
            color: "sage".to_string(),
            tags: vec!["iş".to_string(), "acil".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            reminder_notified: false,
            active_tab_id: tab1.id.clone(),
            tabs: vec![tab1, tab2],
            created_at: updated_at.to_string(),
            updated_at: updated_at.to_string(),
            window: NoteWindowState {
                x: 240.0,
                y: 180.0,
                width: 360.0,
                height: 410.0,
                is_pinned: true,
                is_open: true,
                is_collapsed: false,
                is_locked: false,
                keep_open: false,
                is_obscured: false,
                dock_side: Some(DockSide::Right),
                opacity: 0.88,
                font_scale: 1.15,
                pre_collapse_height: Some(410.0),
                pre_dock_bounds: Some(WindowBounds {
                    x: 100.0,
                    y: 120.0,
                    width: 350.0,
                    height: 390.0,
                }),
            },
        }
    }

    #[test]
    fn upsert_get_and_list_preserves_tabs_and_window_geometry() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let note = sample_note("n1", "Görevler", "2026-12-08T18:00:00.000Z");
        db.upsert_note(&note).expect("upsert");

        assert_eq!(db.count_notes().unwrap(), 1);

        let loaded = db.get_note("n1").unwrap().expect("note exists");
        assert_eq!(loaded.title, "Görevler");
        assert_eq!(loaded.color, "sage");
        assert_eq!(loaded.tags, vec!["iş".to_string(), "acil".to_string()]);
        assert_eq!(loaded.tabs.len(), 2);

        db.update_note_tags("n1", &["proje".to_string()], "2026-12-08T18:05:00.000Z")
            .unwrap();
        assert_eq!(
            db.get_note("n1").unwrap().unwrap().tags,
            vec!["proje".to_string()]
        );
        assert_eq!(loaded.window.dock_side, Some(DockSide::Right));
        assert!(loaded.window.is_pinned);
        assert_eq!(loaded.window.pre_dock_bounds.unwrap().width, 350.0);

        // While docked, flush_window_geometry changes neither its place (that is its tab's
        // place on the edge, set by docking and by dragging the tab) nor its size
        db.flush_window_geometry("n1", Some((500.0, 300.0)), Some((420.0, 480.0)))
            .unwrap();
        let while_docked = db.get_note("n1").unwrap().unwrap();
        assert_eq!(while_docked.window.x, loaded.window.x);
        assert_eq!(while_docked.window.y, loaded.window.y);
        assert_eq!(while_docked.window.width, 360.0);

        // Resized beside its edge: the size goes to its pre-dock bounds, not width/height
        db.set_dock_open_size("n1", 420.0, 480.0).unwrap();
        let resized = db.get_note("n1").unwrap().unwrap();
        let bounds = resized.window.pre_dock_bounds.unwrap();
        assert_eq!((bounds.width, bounds.height), (420.0, 480.0));
        assert_eq!((bounds.x, bounds.y), (100.0, 120.0));
        assert_eq!(resized.window.width, 360.0);
        let while_docked = resized;

        // Once undocked & expanded, flush_window_geometry persists its place, width and height
        let mut undocked = while_docked;
        undocked.window.dock_side = None;
        db.update_window_state("n1", &undocked.window).unwrap();
        db.flush_window_geometry("n1", Some((500.0, 300.0)), Some((420.0, 480.0)))
            .unwrap();
        db.set_window_open("n1", false).unwrap();

        let reloaded = db.get_note("n1").unwrap().unwrap();
        assert_eq!(reloaded.window.x, 500.0);
        assert_eq!(reloaded.window.y, 300.0);
        assert_eq!(reloaded.window.width, 420.0);
        assert_eq!(reloaded.window.height, 480.0);
        assert!(!reloaded.window.is_open);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn update_tab_content_rejects_unknown_tab_and_preserves_reminder_notified() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let mut note = sample_note("n1", "Not", "2026-12-08T10:00:00.000Z");
        note.reminder_at = Some("2026-12-08T11:00:00.000Z".to_string());
        db.upsert_note(&note).unwrap();

        // Background reminder marks notified = 1
        db.mark_reminder_notified("n1").unwrap();

        // Unknown tab_id must return error and NOT overwrite tab 0
        let err = db.update_tab_content(
            "n1",
            "non-existent-tab",
            Some("Hatalı"),
            "<p>Bozuk</p>",
            "Bozuk",
            "2026-12-08T11:05:00.000Z",
        );
        assert!(err.is_err());

        let unchanged = db.get_note("n1").unwrap().unwrap();
        assert_eq!(unchanged.tabs[0].plain_text, "Merhaba");

        // Stale upsert with reminder_notified=false for the same reminder_at must NOT reset notified
        db.upsert_note(&note).unwrap();
        let still_notified = db.get_note("n1").unwrap().unwrap();
        assert!(still_notified.reminder_notified);

        // Valid targeted tab update succeeds and keeps reminder_notified=true
        db.update_tab_content(
            "n1",
            "n1-t1",
            Some("Güncel Başlık"),
            "<p>Yeni</p>",
            "Yeni",
            "2026-12-08T11:06:00.000Z",
        )
        .unwrap();

        let updated = db.get_note("n1").unwrap().unwrap();
        assert_eq!(updated.title, "Güncel Başlık");
        assert_eq!(updated.tabs[0].plain_text, "Yeni");
        assert!(updated.reminder_notified);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn import_notes_safe_skips_older_backup_and_preserves_open_windows() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        // Local newer note (Wednesday) and a locally trashed note
        let newer_local = sample_note("n1", "Çarşamba Düzenlemesi", "2026-12-10T12:00:00.000Z");
        let mut trashed_local = sample_note("n2", "Silinen Not", "2026-12-10T12:00:00.000Z");
        trashed_local.deleted_at = Some("2026-12-10T12:00:00.000Z".to_string());
        let older_local = sample_note("n3", "Eski Yerel", "2026-12-08T10:00:00.000Z");

        db.upsert_note(&newer_local).unwrap();
        db.upsert_note(&trashed_local).unwrap();
        db.upsert_note(&older_local).unwrap();

        // Monday backup with old versions of n1, n2, newer version of n3, and missing note n4
        let old_n1 = sample_note("n1", "Pazartesi Eski", "2026-12-08T09:00:00.000Z");
        let old_n2 = sample_note("n2", "Pazartesi Aktif", "2026-12-08T09:00:00.000Z");
        let mut newer_n3 = sample_note("n3", "Yedekten Yeni", "2026-12-11T09:00:00.000Z");
        newer_n3.window.is_open = false;
        let restored_n4 = sample_note("n4", "Kayıp Not", "2026-12-08T09:00:00.000Z");

        let applied = db
            .import_notes_safe(vec![old_n1, old_n2, newer_n3, restored_n4])
            .unwrap();
        assert_eq!(applied.len(), 2);

        // n1 preserved Wednesday edit
        assert_eq!(db.get_note("n1").unwrap().unwrap().title, "Çarşamba Düzenlemesi");
        // n2 stayed trashed
        assert!(db.get_note("n2").unwrap().unwrap().deleted_at.is_some());
        // n3 updated from newer backup AND preserved local open window state
        let n3 = db.get_note("n3").unwrap().unwrap();
        assert_eq!(n3.title, "Yedekten Yeni");
        assert!(n3.window.is_open);
        // n4 inserted cleanly with is_open=false
        let n4 = db.get_note("n4").unwrap().unwrap();
        assert_eq!(n4.title, "Kayıp Not");
        assert!(!n4.window.is_open);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn due_reminders_filters_past_notified_future_archived_and_trashed() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let mut due_note = sample_note("due", "Toplantı", "2026-12-08T10:00:00.000Z");
        due_note.reminder_at = Some("2026-12-08T12:00:00.000Z".to_string());
        db.upsert_note(&due_note).unwrap();

        let mut archived_note = sample_note("archived", "Arşivli", "2026-12-08T10:00:00.000Z");
        archived_note.is_archived = true;
        archived_note.reminder_at = Some("2026-12-08T11:30:00.000Z".to_string());
        db.upsert_note(&archived_note).unwrap();

        let mut future_note = sample_note("future", "Gelecek", "2026-12-08T10:00:00.000Z");
        future_note.reminder_at = Some("2026-12-08T22:00:00.000Z".to_string());
        db.upsert_note(&future_note).unwrap();

        let mut trashed_note = sample_note("trashed", "Silinmiş", "2026-12-08T10:00:00.000Z");
        trashed_note.reminder_at = Some("2026-12-08T11:00:00.000Z".to_string());
        trashed_note.deleted_at = Some(utc_now_iso());
        db.upsert_note(&trashed_note).unwrap();

        let due = db.due_reminders("2026-12-08T15:00:00.000Z").unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, "due");

        // The next one to come due: the earliest still waiting, archived and trashed aside
        assert_eq!(
            db.next_reminder_at().unwrap().as_deref(),
            Some("2026-12-08T12:00:00.000Z")
        );

        db.mark_reminder_notified("due").unwrap();
        let after = db.due_reminders("2026-12-08T15:00:00.000Z").unwrap();
        assert!(after.is_empty());
        assert_eq!(
            db.next_reminder_at().unwrap().as_deref(),
            Some("2026-12-08T22:00:00.000Z")
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn empty_trash_and_permanent_delete_cascade_cleanly() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let active = sample_note("active", "Aktif", "2026-12-08T10:00:00.000Z");
        let mut trashed = sample_note("trash1", "Çöp", "2026-12-08T10:01:00.000Z");
        trashed.deleted_at = Some("2026-12-08T10:02:00.000Z".to_string());

        db.upsert_note(&active).unwrap();
        db.upsert_note(&trashed).unwrap();

        let removed = db.empty_trash().unwrap();
        assert_eq!(removed, vec!["trash1".to_string()]);
        assert_eq!(db.count_notes().unwrap(), 1);
        assert!(db.get_note("trash1").unwrap().is_none());
        assert!(db.get_note("active").unwrap().is_some());

        db.delete_note_permanently("active").unwrap();
        assert_eq!(db.count_notes().unwrap(), 0);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn settings_table_persists_default_color() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        assert_eq!(db.get_setting("default_color").unwrap(), None);
        db.set_setting("default_color", "midnight").unwrap();
        assert_eq!(
            db.get_setting("default_color").unwrap(),
            Some("midnight".to_string())
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn list_note_summaries_computes_checklist_counts_and_omits_html() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let mut note = sample_note("sum1", "Özet Not", "2026-12-08T12:00:00.000Z");
        note.tabs[0].content = concat!(
            "<ul data-type=\"taskList\">",
            "<li data-type=\"taskItem\" data-checked=\"true\"><p>Done</p></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><p>Open</p></li>",
            "</ul>"
        )
        .to_string();
        note.tabs[0].plain_text = "Done Open".to_string();
        note.tags = vec!["iş".to_string()];
        db.upsert_note(&note).unwrap();

        let summaries = db.list_note_summaries().unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].tab_count, 2);
        assert_eq!(summaries[0].tabs[0].plain_text, "Done Open");
        assert_eq!(summaries[0].checklist_done, 1);
        assert_eq!(summaries[0].checklist_total, 2);
        assert_eq!(summaries[0].tags, vec!["iş".to_string()]);
        // The Hub card gets the checklist as lines, not the HTML
        let preview = &summaries[0].tabs[0].preview;
        assert_eq!(preview.len(), 2);
        assert_eq!(
            (preview[0].kind, preview[0].text.as_str(), preview[0].checked),
            (PreviewKind::Task, "Done", true)
        );
        assert_eq!((preview[1].kind, preview[1].checked), (PreviewKind::Task, false));
        // Only the tab the card shows gets a preview
        assert!(summaries[0].tabs[1].preview.is_empty());

        // With the active tab empty, the first tab with text is previewed instead
        let mut empty_active = sample_note("sum2", "Boş sekme", "2026-12-08T13:00:00.000Z");
        empty_active.tabs[0].content = "<p></p>".to_string();
        empty_active.tabs[0].plain_text = String::new();
        db.upsert_note(&empty_active).unwrap();
        let summaries = db.list_note_summaries().unwrap();
        let sum2 = summaries.iter().find(|n| n.id == "sum2").unwrap();
        assert!(sum2.tabs[0].preview.is_empty());
        assert_eq!(sum2.tabs[1].preview[0].text, "Detay");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn obscured_flag_round_trips_through_upsert_and_window_updates() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        let mut note = sample_note("hidden", "Hidden", "2026-12-09T10:00:00.000Z");
        note.window.is_obscured = true;
        db.upsert_note(&note).unwrap();
        assert!(db.get_note("hidden").unwrap().unwrap().window.is_obscured);
        assert!(db.list_note_summaries().unwrap()[0].window.is_obscured);

        let mut win = db.get_note("hidden").unwrap().unwrap().window;
        win.is_obscured = false;
        db.update_window_state("hidden", &win).unwrap();
        assert!(!db.get_note("hidden").unwrap().unwrap().window.is_obscured);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn keep_open_flag_round_trips_through_upsert_and_window_updates() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let mut note = sample_note("keep", "Hep Açık", "2026-12-09T10:00:00.000Z");
        note.window.keep_open = true;
        db.upsert_note(&note).expect("upsert");
        assert!(db.get_note("keep").unwrap().unwrap().window.keep_open);
        assert!(db.list_notes().unwrap()[0].window.keep_open);

        let mut win = db.get_note("keep").unwrap().unwrap().window;
        win.keep_open = false;
        db.update_window_state("keep", &win).unwrap();
        assert!(!db.get_note("keep").unwrap().unwrap().window.keep_open);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn full_text_search_finds_titles_tags_and_tab_text_and_stays_in_sync() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        assert!(db.fts_available, "bundled SQLite should ship FTS5");

        let mut note = sample_note("fts1", "Alışveriş Listesi", "2026-12-09T10:00:00.000Z");
        note.tags = vec!["market".to_string()];
        note.tabs[0].plain_text = "Süt, ekmek ve IŞIK ampulü".to_string();
        db.upsert_note(&note).unwrap();
        db.upsert_note(&sample_note("fts2", "Toplantı", "2026-12-09T10:00:00.000Z"))
            .unwrap();

        // Title, tag and tab text, case- and I/ı-insensitive, substring (mid-word) matches
        assert_eq!(db.search_note_ids("alışveriş").unwrap(), vec!["fts1".to_string()]);
        assert_eq!(db.search_note_ids("#MARK").unwrap(), vec!["fts1".to_string()]);
        assert_eq!(db.search_note_ids("ışık").unwrap(), vec!["fts1".to_string()]);
        assert_eq!(db.search_note_ids("mpul").unwrap(), vec!["fts1".to_string()]);
        // Short queries (< 3 chars) use the LIKE path, Turkish capitals included
        assert!(db.search_note_ids("sü").unwrap().contains(&"fts1".to_string()));
        assert!(db.search_note_ids("ış").unwrap().contains(&"fts1".to_string()));
        assert!(db.search_note_ids("ŞI").unwrap().contains(&"fts1".to_string()));
        assert!(db.search_note_ids("").unwrap().is_empty());
        // LIKE wildcards are literal
        assert!(db.search_note_ids("%").unwrap().is_empty());

        // Edits re-index, deletes drop out
        note.tabs[0].plain_text = "Sadece yumurta".to_string();
        db.upsert_note(&note).unwrap();
        assert!(db.search_note_ids("ampul").unwrap().is_empty());
        assert_eq!(db.search_note_ids("yumurta").unwrap(), vec!["fts1".to_string()]);
        db.delete_note_permanently("fts1").unwrap();
        assert!(db.search_note_ids("yumurta").unwrap().is_empty());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn docked_tabs_list_only_open_active_docked_notes() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        let now = "2026-12-09T10:00:00.000Z";

        let mut docked = sample_note("dock1", "Kenar", now);
        docked.window.dock_side = Some(DockSide::Right);
        docked.window.y = 300.0;
        docked.reminder_at = Some("2026-12-10T09:00:00.000Z".to_string());
        docked.reminder_notified = false;
        db.upsert_note(&docked).unwrap();

        // A reminder that already went off no longer rings the tab's bell
        let mut rung = sample_note("dock4", "Çaldı", now);
        rung.window.dock_side = Some(DockSide::Top);
        rung.window.x = 500.0;
        rung.reminder_at = Some("2026-12-09T09:00:00.000Z".to_string());
        rung.reminder_notified = true;
        db.upsert_note(&rung).unwrap();

        let mut closed = sample_note("dock2", "Kapalı", now);
        closed.window.dock_side = Some(DockSide::Left);
        closed.window.is_open = false;
        db.upsert_note(&closed).unwrap();

        let mut archived = sample_note("dock3", "Arşiv", now);
        archived.window.dock_side = Some(DockSide::Left);
        archived.is_archived = true;
        db.upsert_note(&archived).unwrap();

        let mut free = sample_note("free", "Serbest", now);
        free.window.dock_side = None;
        db.upsert_note(&free).unwrap();

        let mut tabs = db.list_docked_tabs().unwrap();
        tabs.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, "dock1");
        assert_eq!(tabs[0].side, DockSide::Right);
        assert_eq!(tabs[0].y, 300.0);
        assert_eq!(tabs[0].title, "Kenar");
        assert!(tabs[0].has_reminder);
        assert_eq!(tabs[1].id, "dock4");
        assert_eq!(tabs[1].side, DockSide::Top);
        assert!(!tabs[1].has_reminder);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sync_state_outlives_the_note_and_can_be_cleared() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        let note = sample_note("synced", "Senkron", "2026-12-10T10:00:00.000Z");
        db.upsert_note(&note).unwrap();

        db.set_sync_base("synced", Some(("{\"id\":\"synced\"}", "sha1"))).unwrap();
        db.set_sync_base("synced", Some(("{\"id\":\"synced\"}", "sha2"))).unwrap();
        db.delete_note_permanently("synced").unwrap();
        let bases = db.sync_bases().unwrap();
        assert_eq!(bases.get("synced").map(|b| b.1.as_str()), Some("sha2"));

        db.set_sync_base("synced", None).unwrap();
        assert!(db.sync_bases().unwrap().is_empty());
        db.set_sync_base("other", Some(("{}", "sha3"))).unwrap();
        db.clear_sync_bases().unwrap();
        assert!(db.sync_bases().unwrap().is_empty());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_note_written_after_its_fingerprint_is_left_alone() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        let now = "2026-12-10T10:00:00.000Z";
        let note = sample_note("n1", "Senkron", now);
        db.upsert_note(&note).unwrap();

        assert_eq!(db.note_fingerprint("missing").unwrap(), None);
        let before = db.note_fingerprint("n1").unwrap();
        assert!(before.is_some());
        assert_eq!(db.note_fingerprint("n1").unwrap(), before);

        // The user saved the note meanwhile: sync's version is not written over it
        let mut saved = note.clone();
        saved.tabs[0].content = "<p>Yeni</p>".to_string();
        db.upsert_note(&saved).unwrap();
        let mut from_sync = note.clone();
        from_sync.title = "Repodan".to_string();
        assert!(!db.upsert_note_if_unchanged(&from_sync, before).unwrap());
        assert_eq!(db.get_note("n1").unwrap().unwrap().tabs[0].content, "<p>Yeni</p>");
        assert!(!db.delete_note_if_unchanged("n1", before.unwrap()).unwrap());
        assert!(db.get_note("n1").unwrap().is_some());

        // Nothing changed since: written, then deleted
        let now_fp = db.note_fingerprint("n1").unwrap();
        assert!(db.upsert_note_if_unchanged(&from_sync, now_fp).unwrap());
        assert_eq!(db.get_note("n1").unwrap().unwrap().title, "Repodan");
        assert!(db.upsert_note_if_unchanged(&sample_note("n2", "Yeni", now), None).unwrap());
        let fp = db.note_fingerprint("n1").unwrap().unwrap();
        assert!(db.delete_note_if_unchanged("n1", fp).unwrap());
        assert!(db.get_note("n1").unwrap().is_none());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_moved_window_never_moves_a_docked_notes_tab() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");
        let now = "2026-12-10T10:00:00.000Z";

        let mut docked = sample_note("top", "Üst", now);
        docked.window.dock_side = Some(DockSide::Top);
        docked.window.x = 900.0;
        docked.window.y = 0.0;
        db.upsert_note(&docked).unwrap();
        let mut free = sample_note("free", "Serbest", now);
        free.window.dock_side = None;
        db.upsert_note(&free).unwrap();

        // Its hidden window moved to the screen's corner: the tab stays where it was
        db.flush_window_geometry("top", Some((0.0, -8.0)), None).unwrap();
        let after = db.get_note("top").unwrap().unwrap();
        assert_eq!((after.window.x, after.window.y), (900.0, 0.0));

        // A free note still keeps where it was moved to
        db.flush_window_geometry("free", Some((120.0, 240.0)), None).unwrap();
        let moved = db.get_note("free").unwrap().unwrap();
        assert_eq!((moved.window.x, moved.window.y), (120.0, 240.0));

        let _ = std::fs::remove_file(&path);
    }
}
