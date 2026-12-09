use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::db::Database;
use crate::models::{
    utc_now_iso, CreateNoteInput, NoteRecord, NoteTab, NoteWindowState,
};

pub const DEFAULT_NOTE_WIDTH: f64 = 340.0;
pub const DEFAULT_NOTE_HEIGHT: f64 = 370.0;
pub const MAX_TABS_PER_NOTE: usize = 5;
pub const HUB_THEME_SETTING_KEY: &str = "hub_theme";
pub const APP_LOCALE_SETTING_KEY: &str = "app_locale";
pub const GEOMETRY_DEBOUNCE_MS: u64 = 300;

#[derive(Debug, Clone, Copy)]
pub struct PendingGeometry {
    pub pos: Option<(f64, f64)>,
    pub size: Option<(f64, f64)>,
    /// New size of a docked note resized while opened beside its edge
    pub dock_size: Option<(f64, f64)>,
    pub deadline: Instant,
}

const PALETTE_CYCLE: &[&str] = &[
    "graphite", "amber", "sage", "sky", "lavender", "rose", "pearl", "midnight",
];

pub struct AppState {
    pub db: Database,
    pub attachments_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub is_exiting: AtomicBool,
    pub hide_generation: AtomicU64,
    pub window_open_generation: Mutex<HashMap<String, u64>>,
    /// Docked notes currently opened out beside their edge (runtime only: after a restart every
    /// docked note comes back tucked). Their Move/Resize events are not persisted, so the saved
    /// tab position and the pre-dock bounds stay intact while the note is open.
    dock_open: Mutex<HashSet<String>>,
    /// Note windows created but not yet shown by their page (still loading and painting).
    starting_windows: Mutex<HashSet<String>>,
    /// Bumped whenever a note window is set to be freed or kept: a delayed free only goes
    /// ahead if nothing (opening the note, detaching it) came in between.
    park_generation: Mutex<HashMap<String, u64>>,
    pub pending_geometry: Arc<(Mutex<HashMap<String, PendingGeometry>>, Condvar)>,
    cascade_index: Mutex<u32>,
}

impl AppState {
    pub fn new(db: Database, attachments_dir: PathBuf, backups_dir: PathBuf) -> Self {
        Self {
            db,
            attachments_dir,
            backups_dir,
            is_exiting: AtomicBool::new(false),
            hide_generation: AtomicU64::new(0),
            window_open_generation: Mutex::new(HashMap::new()),
            dock_open: Mutex::new(HashSet::new()),
            starting_windows: Mutex::new(HashSet::new()),
            park_generation: Mutex::new(HashMap::new()),
            pending_geometry: Arc::new((Mutex::new(HashMap::new()), Condvar::new())),
            cascade_index: Mutex::new(0),
        }
    }

    pub fn is_dock_open(&self, note_id: &str) -> bool {
        self.dock_open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(note_id)
    }

    /// Docked notes currently opened out beside their edge.
    pub fn dock_open_ids(&self) -> Vec<String> {
        self.dock_open
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// A note window was just created hidden: its page shows it once painted.
    pub fn window_starting(&self, label: &str) {
        self.starting_windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(label.to_string());
    }

    /// The window has been shown for the first time (or is gone).
    pub fn window_started(&self, label: &str) {
        self.starting_windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(label);
    }

    pub fn is_window_starting(&self, label: &str) -> bool {
        self.starting_windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(label)
    }

    /// Starts a new park attempt for this note (or cancels a pending one): returns the
    /// generation the attempt must still see when it goes ahead.
    pub fn bump_park_generation(&self, note_id: &str) -> u64 {
        let mut map = self.park_generation.lock().unwrap_or_else(|p| p.into_inner());
        let gen = map.entry(note_id.to_string()).or_insert(0);
        *gen += 1;
        *gen
    }

    pub fn park_generation(&self, note_id: &str) -> u64 {
        self.park_generation
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(note_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn set_dock_open(&self, note_id: &str, open: bool) {
        let mut set = self.dock_open.lock().unwrap_or_else(|p| p.into_inner());
        if open {
            set.insert(note_id.to_string());
        } else {
            set.remove(note_id);
        }
    }

    pub fn schedule_window_position(&self, note_id: &str, x: f64, y: f64) {
        let (lock, cvar) = &*self.pending_geometry;
        let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
        let deadline = Instant::now() + Duration::from_millis(GEOMETRY_DEBOUNCE_MS);
        map.entry(note_id.to_string())
            .and_modify(|entry| {
                entry.pos = Some((x, y));
                entry.deadline = deadline;
            })
            .or_insert(PendingGeometry {
                pos: Some((x, y)),
                size: None,
                dock_size: None,
                deadline,
            });
        cvar.notify_one();
    }

    pub fn schedule_window_size(&self, note_id: &str, width: f64, height: f64) {
        let (lock, cvar) = &*self.pending_geometry;
        let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
        let deadline = Instant::now() + Duration::from_millis(GEOMETRY_DEBOUNCE_MS);
        map.entry(note_id.to_string())
            .and_modify(|entry| {
                entry.size = Some((width, height));
                entry.deadline = deadline;
            })
            .or_insert(PendingGeometry {
                pos: None,
                size: Some((width, height)),
                dock_size: None,
                deadline,
            });
        cvar.notify_one();
    }

    /// A docked note resized while opened beside its edge: it opens at this size next
    /// time and keeps it when it is detached.
    pub fn schedule_dock_open_size(&self, note_id: &str, width: f64, height: f64) {
        let (lock, cvar) = &*self.pending_geometry;
        let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
        let deadline = Instant::now() + Duration::from_millis(GEOMETRY_DEBOUNCE_MS);
        map.entry(note_id.to_string())
            .and_modify(|entry| {
                entry.dock_size = Some((width, height));
                entry.deadline = deadline;
            })
            .or_insert(PendingGeometry {
                pos: None,
                size: None,
                dock_size: Some((width, height)),
                deadline,
            });
        cvar.notify_one();
    }

    fn persist_geometry(&self, note_id: &str, geom: &PendingGeometry) {
        let _ = self.db.flush_window_geometry(note_id, geom.pos, geom.size);
        if let Some((width, height)) = geom.dock_size {
            let _ = self.db.set_dock_open_size(note_id, width, height);
        }
    }

    /// Immediately persists and clears any debounced Move/Resize entry for `note_id`.
    pub fn flush_window_geometry(&self, note_id: &str) {
        let pending = {
            let (lock, _) = &*self.pending_geometry;
            let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
            map.remove(note_id)
        };
        if let Some(geom) = pending {
            self.persist_geometry(note_id, &geom);
        }
    }

    /// Immediately persists and clears all debounced Move/Resize entries across all notes.
    pub fn flush_all_window_geometry(&self) {
        let drained: Vec<(String, PendingGeometry)> = {
            let (lock, _) = &*self.pending_geometry;
            let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
            map.drain().collect()
        };
        for (note_id, geom) in drained {
            self.persist_geometry(&note_id, &geom);
        }
    }

    /// Flushes entries whose debounce deadline has elapsed. Used by the single background worker.
    /// Returns the docked notes whose size was saved, so their window can be put back
    /// flush with its edge.
    pub fn flush_due_window_geometry(&self, now: Instant) -> Vec<String> {
        let due: Vec<(String, PendingGeometry)> = {
            let (lock, _) = &*self.pending_geometry;
            let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
            let due_keys: Vec<String> = map
                .iter()
                .filter(|(_, g)| g.deadline <= now)
                .map(|(k, _)| k.clone())
                .collect();
            let mut out = Vec::with_capacity(due_keys.len());
            for k in due_keys {
                if let Some(v) = map.remove(&k) {
                    out.push((k, v));
                }
            }
            out
        };
        let mut resized_docked = Vec::new();
        for (note_id, geom) in due {
            self.persist_geometry(&note_id, &geom);
            if geom.dock_size.is_some() {
                resized_docked.push(note_id);
            }
        }
        resized_docked
    }

    pub fn seed_welcome_note(&self) -> Result<NoteRecord, String> {
        let now = utc_now_iso();
        let note_id = Uuid::new_v4().to_string();
        let tab1_id = Uuid::new_v4().to_string();
        let tab2_id = Uuid::new_v4().to_string();

        #[cfg(target_os = "macos")]
        let tab1_html = concat!(
            "<p>Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır.</p>",
            "<ul data-type=\"taskList\">",
            "<li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked=\"checked\"><span></span></label><div><p>Üst kısma gelerek araç çubuğunu aç</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p><strong>⌘ + V</strong> ile ekran görüntüsü veya kod yapıştır</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p>Bir dosya veya klasörü sürükleyip bırak</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p><strong>⌃ + ⌥ + N</strong> ile her yerden yeni not aç</p></div></li>",
            "</ul>"
        )
        .to_string();

        #[cfg(not(target_os = "macos"))]
        let tab1_html = concat!(
            "<p>Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır.</p>",
            "<ul data-type=\"taskList\">",
            "<li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked=\"checked\"><span></span></label><div><p>Üst kısma gelerek araç çubuğunu aç</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p><strong>Ctrl + V</strong> ile ekran görüntüsü veya kod yapıştır</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p>Bir dosya veya klasörü sürükleyip bırak</p></div></li>",
            "<li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\"><span></span></label><div><p><strong>Ctrl + Shift + N</strong> ile her yerden yeni not aç</p></div></li>",
            "</ul>"
        )
        .to_string();

        #[cfg(target_os = "macos")]
        let tab1_plain = concat!(
            "Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır. ",
            "Üst kısma gelerek araç çubuğunu aç. ⌘ + V ile ekran görüntüsü veya kod yapıştır. ",
            "Bir dosya veya klasörü sürükleyip bırak. ⌃ + ⌥ + N ile her yerden yeni not aç."
        )
        .to_string();

        #[cfg(not(target_os = "macos"))]
        let tab1_plain = concat!(
            "Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır. ",
            "Üst kısma gelerek araç çubuğunu aç. Ctrl + V ile ekran görüntüsü veya kod yapıştır. ",
            "Bir dosya veya klasörü sürükleyip bırak. Ctrl + Shift + N ile her yerden yeni not aç."
        )
        .to_string();

        #[cfg(target_os = "macos")]
        let tab2_html = concat!(
            "<p>Tek bir yapışkan not içinde <strong>5 sekmeye kadar</strong> farklı sayfalar tutabilirsin.</p>",
            "<pre><code class=\"language-typescript\">// Kısayollar\n",
            "⌃ + ⌥ + N    // Yeni not\n",
            "⌃ + ⌥ + V    // Panodan not\n",
            "⌘ + L        // Kilitle / Aç\n",
            "⌘ + ⇧ + M    // Daralt / Genişlet\n",
            "⌘ + Scroll   // Yazı boyutu</code></pre>"
        )
        .to_string();

        #[cfg(not(target_os = "macos"))]
        let tab2_html = concat!(
            "<p>Tek bir yapışkan not içinde <strong>5 sekmeye kadar</strong> farklı sayfalar tutabilirsin.</p>",
            "<pre><code class=\"language-typescript\">// Kısayollar\n",
            "Ctrl + Shift + N  // Yeni not\n",
            "Ctrl + L          // Kilitle / Aç\n",
            "Ctrl + M          // Daralt / Genişlet\n",
            "Ctrl + Scroll     // Yazı boyutu</code></pre>"
        )
        .to_string();

        #[cfg(target_os = "macos")]
        let tab2_plain = "Tek bir yapışkan not içinde 5 sekmeye kadar farklı sayfalar tutabilirsin. Kısayollar: ⌃ + ⌥ + N, ⌃ + ⌥ + V, ⌘ + L, ⌘ + ⇧ + M, ⌘ + Scroll.".to_string();

        #[cfg(not(target_os = "macos"))]
        let tab2_plain = "Tek bir yapışkan not içinde 5 sekmeye kadar farklı sayfalar tutabilirsin. Kısayollar: Ctrl+Shift+N, Ctrl+L, Ctrl+M, Ctrl+Scroll.".to_string();

        let note = NoteRecord {
            id: note_id.clone(),
            title: "Stash'e Hoş Geldin".to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec!["rehber".to_string()],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            reminder_notified: false,
            active_tab_id: tab1_id.clone(),
            tabs: vec![
                NoteTab {
                    id: tab1_id,
                    note_id: note_id.clone(),
                    title: "Başlangıç".to_string(),
                    content: tab1_html,
                    plain_text: tab1_plain,
                    position: 0,
                    updated_at: now.clone(),
                },
                NoteTab {
                    id: tab2_id,
                    note_id: note_id.clone(),
                    title: "Kısayollar".to_string(),
                    content: tab2_html,
                    plain_text: tab2_plain,
                    position: 1,
                    updated_at: now.clone(),
                },
            ],
            created_at: now.clone(),
            updated_at: now,
            window: NoteWindowState {
                x: 110.0,
                y: 96.0,
                width: 360.0,
                height: 400.0,
                is_pinned: false,
                is_open: true,
                is_collapsed: false,
                is_locked: false,
                keep_open: false,
                is_obscured: false,
                dock_side: None,
                opacity: 0.94,
                font_scale: 1.0,
                pre_collapse_height: None,
                pre_dock_bounds: None,
            },
        };

        self.db.upsert_note(&note)?;
        if let Ok(mut idx) = self.cascade_index.lock() {
            *idx = 1;
        }
        Ok(note)
    }

    pub fn create_note(&self, input: CreateNoteInput) -> Result<NoteRecord, String> {
        let idx = {
            let mut guard = self.cascade_index.lock().unwrap();
            let current = *guard;
            *guard = current.wrapping_add(1);
            current
        };

        let offset = ((idx % 8) as f64) * 32.0;
        let color = input
            .color
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| PALETTE_CYCLE[(idx as usize) % PALETTE_CYCLE.len()].to_string());

        let now = utc_now_iso();
        let note_id = Uuid::new_v4().to_string();
        let tab_id = Uuid::new_v4().to_string();

        let note = NoteRecord {
            id: note_id.clone(),
            title: input.title.unwrap_or_default(),
            title_color: None,
            color,
            tags: self.db.normalize_tags(input.tags.unwrap_or_default()),
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            reminder_notified: false,
            active_tab_id: tab_id.clone(),
            tabs: vec![NoteTab {
                id: tab_id,
                note_id: note_id.clone(),
                title: "Sayfa 1".to_string(),
                content: input.content.unwrap_or_default(),
                plain_text: input.plain_text.unwrap_or_default(),
                position: 0,
                updated_at: now.clone(),
            }],
            created_at: now.clone(),
            updated_at: now,
            window: NoteWindowState {
                x: 120.0 + offset,
                y: 100.0 + offset,
                width: DEFAULT_NOTE_WIDTH,
                height: DEFAULT_NOTE_HEIGHT,
                is_pinned: false,
                is_open: true,
                is_collapsed: false,
                is_locked: false,
                keep_open: false,
                is_obscured: false,
                dock_side: None,
                opacity: 0.93,
                font_scale: 1.0,
                pre_collapse_height: None,
                pre_dock_bounds: None,
            },
        };

        self.db.upsert_note(&note)?;
        Ok(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_and_create_notes_cascade_positions_and_persist() {
        let db_path = std::env::temp_dir().join(format!("stash-state-{}.sqlite", Uuid::new_v4()));
        let attach_dir = std::env::temp_dir().join(format!("stash-state-att-{}", Uuid::new_v4()));
        let backups_dir = std::env::temp_dir().join(format!("stash-state-bak-{}", Uuid::new_v4()));
        let db = Database::init(&db_path).expect("init db");
        let state = AppState::new(db, attach_dir.clone(), backups_dir.clone());

        let welcome = state.seed_welcome_note().expect("seed welcome");
        assert_eq!(welcome.tabs.len(), 2);
        assert_eq!(welcome.active_tab_id, welcome.tabs[0].id);

        let n1 = state
            .create_note(CreateNoteInput {
                tags: Some(vec!["#Işık".to_string(), "ışık".to_string()]),
                ..Default::default()
            })
            .expect("create n1");
        assert_eq!(n1.tags, vec!["ışık".to_string()]);
        let n2 = state.create_note(Default::default()).expect("create n2");

        assert_ne!(n1.id, n2.id);
        assert!(n2.window.x > n1.window.x);
        assert!(n2.window.y > n1.window.y);
        assert_ne!(n1.color, n2.color);
        assert_eq!(state.db.count_notes().unwrap(), 3);

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&attach_dir);
        let _ = std::fs::remove_dir_all(&backups_dir);
    }

    #[test]
    fn debounced_geometry_uses_last_write_wins_and_respects_collapse_and_dock_flags() {
        let db_path = std::env::temp_dir().join(format!("stash-geom-{}.sqlite", Uuid::new_v4()));
        let attach_dir = std::env::temp_dir().join(format!("stash-geom-att-{}", Uuid::new_v4()));
        let backups_dir = std::env::temp_dir().join(format!("stash-geom-bak-{}", Uuid::new_v4()));
        let db = Database::init(&db_path).expect("init db");
        let state = AppState::new(db, attach_dir.clone(), backups_dir.clone());

        let mut note = state.create_note(Default::default()).expect("create note");

        // Rapid move + resize updates -> last value wins, nothing written before flush
        state.schedule_window_position(&note.id, 200.0, 210.0);
        state.schedule_window_position(&note.id, 350.0, 420.0);
        state.schedule_window_size(&note.id, 400.0, 500.0);
        state.schedule_window_size(&note.id, 460.0, 520.0);

        let before_flush = state.db.get_note(&note.id).unwrap().unwrap();
        assert_ne!(before_flush.window.x, 350.0);

        // Flush immediately -> latest position & size persisted
        state.flush_window_geometry(&note.id);
        let after_flush = state.db.get_note(&note.id).unwrap().unwrap();
        assert_eq!(after_flush.window.x, 350.0);
        assert_eq!(after_flush.window.y, 420.0);
        assert_eq!(after_flush.window.width, 460.0);
        assert_eq!(after_flush.window.height, 520.0);

        // Collapsed -> the compact pill size is never persisted; expanded width/height stay
        note = after_flush;
        note.window.is_collapsed = true;
        state.db.update_window_state(&note.id, &note.window).unwrap();
        state.schedule_window_size(&note.id, 230.0, 36.0);
        state.flush_all_window_geometry();
        let after_collapse = state.db.get_note(&note.id).unwrap().unwrap();
        assert_eq!(after_collapse.window.width, 460.0);
        assert_eq!(after_collapse.window.height, 520.0);

        // Docked -> resize skips both width and height
        let mut docked = after_collapse;
        docked.window.is_collapsed = false;
        docked.window.dock_side = Some(crate::models::DockSide::Right);
        state.db.update_window_state(&docked.id, &docked.window).unwrap();
        state.schedule_window_size(&docked.id, 42.0, 196.0);
        state.flush_window_geometry(&docked.id);
        let after_dock = state.db.get_note(&docked.id).unwrap().unwrap();
        assert_eq!(after_dock.window.width, 460.0);
        assert_eq!(after_dock.window.height, 520.0);

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&attach_dir);
        let _ = std::fs::remove_dir_all(&backups_dir);
    }
}
