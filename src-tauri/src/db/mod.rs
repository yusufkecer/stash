use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{DockSide, NoteRecord, NoteTab, NoteWindowState, WindowBounds};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn init(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Veritabanı klasörü oluşturulamadı: {e}"))?;
        }

        let conn = Connection::open(path)
            .map_err(|e| format!("SQLite bağlantısı açılamadı: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                color TEXT NOT NULL DEFAULT 'amber',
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
            ",
        )
        .map_err(|e| format!("SQLite şeması oluşturulamadı: {e}"))?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn count_notes(&self) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .map_err(|e| e.to_string())
    }

    pub fn upsert_note(&self, note: &NoteRecord) -> Result<(), String> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        tx.execute(
            "
            INSERT INTO notes (
                id, title, color, is_archived, deleted_at,
                reminder_at, reminder_notified, active_tab_id,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                color = excluded.color,
                is_archived = excluded.is_archived,
                deleted_at = excluded.deleted_at,
                reminder_at = excluded.reminder_at,
                reminder_notified = excluded.reminder_notified,
                active_tab_id = excluded.active_tab_id,
                updated_at = excluded.updated_at
            ",
            params![
                note.id,
                note.title,
                note.color,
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
                pre_collapse_height, pre_dock_x, pre_dock_y, pre_dock_width, pre_dock_height
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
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
                pre_dock_height = excluded.pre_dock_height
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
            ],
        )
        .map_err(|e| e.to_string())?;

        tx.commit().map_err(|e| e.to_string())
    }

    pub fn update_window_state(&self, note_id: &str, w: &NoteWindowState) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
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
                pre_dock_x = ?14, pre_dock_y = ?15, pre_dock_width = ?16, pre_dock_height = ?17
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
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_window_position(&self, note_id: &str, x: f64, y: f64) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE note_windows SET x = ?2, y = ?3 WHERE note_id = ?1",
            params![note_id, x, y],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_window_size(
        &self,
        note_id: &str,
        width: f64,
        height_opt: Option<f64>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        if let Some(h) = height_opt {
            conn.execute(
                "UPDATE note_windows SET width = ?2, height = ?3 WHERE note_id = ?1",
                params![note_id, width, h],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE note_windows SET width = ?2 WHERE note_id = ?1",
                params![note_id, width],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn set_window_open(&self, note_id: &str, is_open: bool) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE note_windows SET is_open = ?2 WHERE note_id = ?1",
            params![note_id, is_open as i32],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_note(&self, id: &str) -> Result<Option<NoteRecord>, String> {
        let conn = self.conn.lock().unwrap();

        let row = conn
            .query_row(
                "
                SELECT
                    n.id, n.title, n.color, n.is_archived, n.deleted_at,
                    n.reminder_at, n.reminder_notified, n.active_tab_id,
                    n.created_at, n.updated_at,
                    w.x, w.y, w.width, w.height,
                    w.is_pinned, w.is_open, w.is_collapsed, w.is_locked,
                    w.dock_side, w.opacity, w.font_scale,
                    w.pre_collapse_height,
                    w.pre_dock_x, w.pre_dock_y, w.pre_dock_width, w.pre_dock_height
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
        let conn = self.conn.lock().unwrap();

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
                    n.id, n.title, n.color, n.is_archived, n.deleted_at,
                    n.reminder_at, n.reminder_notified, n.active_tab_id,
                    n.created_at, n.updated_at,
                    w.x, w.y, w.width, w.height,
                    w.is_pinned, w.is_open, w.is_collapsed, w.is_locked,
                    w.dock_side, w.opacity, w.font_scale,
                    w.pre_collapse_height,
                    w.pre_dock_x, w.pre_dock_y, w.pre_dock_width, w.pre_dock_height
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

    pub fn due_reminders(&self, now_iso: &str) -> Result<Vec<(String, String)>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "
                SELECT id, title
                FROM notes
                WHERE reminder_at IS NOT NULL
                  AND reminder_notified = 0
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

    pub fn mark_reminder_notified(&self, note_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE notes SET reminder_notified = 1 WHERE id = ?1",
            params![note_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_note_permanently(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM notes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn empty_trash(&self) -> Result<Vec<String>, String> {
        let conn = self.conn.lock().unwrap();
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

    fn map_note_row(r: &rusqlite::Row<'_>) -> NoteRecord {
        let dock_str: Option<String> = r.get(18).unwrap_or(None);
        let pdx: Option<f64> = r.get(22).unwrap_or(None);
        let pdy: Option<f64> = r.get(23).unwrap_or(None);
        let pdw: Option<f64> = r.get(24).unwrap_or(None);
        let pdh: Option<f64> = r.get(25).unwrap_or(None);

        let pre_dock_bounds = match (pdx, pdy, pdw, pdh) {
            (Some(x), Some(y), Some(width), Some(height)) => Some(WindowBounds {
                x,
                y,
                width,
                height,
            }),
            _ => None,
        };

        NoteRecord {
            id: r.get(0).unwrap_or_default(),
            title: r.get(1).unwrap_or_default(),
            color: r.get(2).unwrap_or_else(|_| "amber".to_string()),
            is_archived: r.get::<_, i32>(3).unwrap_or(0) != 0,
            deleted_at: r.get(4).unwrap_or(None),
            reminder_at: r.get(5).unwrap_or(None),
            reminder_notified: r.get::<_, i32>(6).unwrap_or(0) != 0,
            active_tab_id: r.get(7).unwrap_or_default(),
            tabs: Vec::new(),
            created_at: r.get(8).unwrap_or_default(),
            updated_at: r.get(9).unwrap_or_default(),
            window: NoteWindowState {
                x: r.get(10).unwrap_or(120.0),
                y: r.get(11).unwrap_or(100.0),
                width: r.get(12).unwrap_or(330.0),
                height: r.get(13).unwrap_or(360.0),
                is_pinned: r.get::<_, i32>(14).unwrap_or(0) != 0,
                is_open: r.get::<_, i32>(15).unwrap_or(1) != 0,
                is_collapsed: r.get::<_, i32>(16).unwrap_or(0) != 0,
                is_locked: r.get::<_, i32>(17).unwrap_or(0) != 0,
                dock_side: dock_str.as_deref().and_then(DockSide::from_str),
                opacity: r.get(19).unwrap_or(0.92),
                font_scale: r.get(20).unwrap_or(1.0),
                pre_collapse_height: r.get(21).unwrap_or(None),
                pre_dock_bounds,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::utc_now_iso;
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
            color: "sage".to_string(),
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
        assert_eq!(loaded.tabs.len(), 2);
        assert_eq!(loaded.tabs[0].title, "Sayfa 1");
        assert_eq!(loaded.tabs[1].title, "Sayfa 2");
        assert_eq!(loaded.window.dock_side, Some(DockSide::Right));
        assert!(loaded.window.is_pinned);
        assert_eq!(loaded.window.pre_dock_bounds.unwrap().width, 350.0);

        // Update position, size, open flag independently
        db.update_window_position("n1", 500.0, 300.0).unwrap();
        db.update_window_size("n1", 420.0, Some(480.0)).unwrap();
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
    fn due_reminders_filters_past_notified_future_and_trashed() {
        let path = temp_db_path();
        let db = Database::init(&path).expect("init db");

        let mut due_note = sample_note("due", "Toplantı", "2026-12-08T10:00:00.000Z");
        due_note.reminder_at = Some("2026-12-08T12:00:00.000Z".to_string());
        db.upsert_note(&due_note).unwrap();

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

        db.mark_reminder_notified("due").unwrap();
        let after = db.due_reminders("2026-12-08T15:00:00.000Z").unwrap();
        assert!(after.is_empty());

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
}
