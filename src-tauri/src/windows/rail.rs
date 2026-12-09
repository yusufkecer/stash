//! Edge rails: every tucked edge tab is drawn by one shared window per screen edge.
//!
//! A docked note only has a window of its own while it is opened out beside its edge.
//! Tucked tabs live on a rail: a transparent, always-on-top strip as tall as the monitor.
//! The rail ignores the mouse (clicks pass through to whatever is underneath) except while
//! the pointer is over one of its tabs, which a small background loop checks every 40 ms.
//! One rail costs one WebView no matter how many tabs it shows.

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Position, Size,
    WebviewUrl, WebviewWindowBuilder,
};

use super::{monitor_logical_rect, DOCK_HEIGHT, DOCK_WIDTH};
use crate::models::{DockSide, DockedTab};
use crate::state::AppState;

pub const RAIL_LABEL_PREFIX: &str = "rail-";
/// Free space kept above and below edge tabs (same clamp as docking uses).
pub const DOCK_EDGE_MARGIN: f64 = 48.0;
/// Cursor checks: often while the pointer is near a rail, rarely while it is far away.
const CURSOR_POLL_NEAR: Duration = Duration::from_millis(40);
const CURSOR_POLL_FAR: Duration = Duration::from_millis(150);
/// "Near" = within this many physical px of a rail, horizontally.
const NEAR_RAIL_DISTANCE: f64 = 300.0;
/// Monitor layout is re-read at most this often (it costs a main-thread round trip).
const MONITOR_CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RailTab {
    pub id: String,
    pub title: String,
    pub color: String,
    pub opacity: f64,
    /// Top of the tab in logical px from the top of the rail (the top of the monitor).
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RailSnapshot {
    pub side: DockSide,
    pub tabs: Vec<RailTab>,
}

#[derive(Debug, Clone)]
struct RailEntry {
    side: DockSide,
    /// Monitor top and height in logical px (tab y is stored in the DB relative to these).
    monitor_top: f64,
    monitor_height: f64,
    /// Rail window rect in physical px and the monitor's scale factor.
    phys_x: i32,
    phys_y: i32,
    phys_w: u32,
    phys_h: u32,
    scale: f64,
    tabs: Vec<RailTab>,
    /// A tab is being dragged: keep taking the mouse even when it leaves the tab rects.
    interacting: bool,
    /// Whether the window currently takes mouse input (false = clicks pass through).
    accepting_cursor: bool,
}

impl RailEntry {
    fn snapshot(&self) -> RailSnapshot {
        RailSnapshot {
            side: self.side,
            tabs: self.tabs.clone(),
        }
    }

    fn is_near(&self, x: f64) -> bool {
        let left = self.phys_x as f64 - NEAR_RAIL_DISTANCE;
        let right = self.phys_x as f64 + self.phys_w as f64 + NEAR_RAIL_DISTANCE;
        x >= left && x < right
    }

    fn hit(&self, x: f64, y: f64) -> bool {
        let left = self.phys_x as f64;
        if x < left || x >= left + self.phys_w as f64 {
            return false;
        }
        let tab_h = DOCK_HEIGHT * self.scale;
        self.tabs.iter().any(|tab| {
            let top = self.phys_y as f64 + tab.y * self.scale;
            y >= top && y < top + tab_h
        })
    }
}

struct MonitorCache {
    monitors: Vec<Monitor>,
    primary: Option<Monitor>,
    /// Position, size and scale of every monitor: tells a real layout change apart.
    layout: Vec<(i32, i32, u32, u32, u64)>,
    fetched: Instant,
}

fn monitor_layout(monitors: &[Monitor]) -> Vec<(i32, i32, u32, u32, u64)> {
    monitors
        .iter()
        .map(|m| {
            (
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
                m.scale_factor().to_bits(),
            )
        })
        .collect()
}

/// Runtime state of the rails and of note windows closed by the app (managed by Tauri).
#[derive(Default)]
pub struct RailState {
    rails: Mutex<HashMap<String, RailEntry>>,
    /// Notes whose window the app is closing without closing the note (it stays `is_open`).
    parked: Mutex<HashSet<String>>,
    /// Tabs hidden by "hide all notes" until "show all" (or until that note is used again).
    hidden_tabs: Mutex<HashSet<String>>,
    /// The tabs the rails were last built from: an unchanged list skips the rebuild.
    last_tabs: Mutex<Option<Vec<DockedTab>>>,
    monitor_cache: Mutex<Option<MonitorCache>>,
    dirty: Mutex<bool>,
    wake: Condvar,
}

impl RailState {
    pub fn park(&self, note_id: &str) {
        self.parked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(note_id.to_string());
    }

    pub fn is_parked(&self, note_id: &str) -> bool {
        self.parked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(note_id)
    }

    pub fn take_parked(&self, note_id: &str) -> bool {
        self.parked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(note_id)
    }

    /// "Hide all": these tabs disappear until "show all" or until their note is used again.
    pub fn hide_tabs(&self, note_ids: Vec<String>) {
        self.hidden_tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .extend(note_ids);
    }

    pub fn unhide(&self, note_id: &str) {
        self.hidden_tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(note_id);
    }

    pub fn unhide_all(&self) {
        self.hidden_tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }

    fn hidden_snapshot(&self) -> HashSet<String> {
        self.hidden_tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

/// Asks the rail loop to rebuild the rails from the DB. Cheap: call it after any change.
pub fn request_sync(app: &AppHandle) {
    if let Some(rails) = app.try_state::<RailState>() {
        *rails.dirty.lock().unwrap_or_else(|p| p.into_inner()) = true;
        rails.wake.notify_all();
    }
}

/// One background thread syncs the rail windows (window creation must stay off the main
/// thread) and, while any rail exists, switches its click-through on and off under the cursor.
pub fn start_rail_loop(app: AppHandle) {
    std::thread::spawn(move || {
        let mut interval = CURSOR_POLL_FAR;
        let mut last_layout_check = Instant::now();
        loop {
            let Some(rails) = app.try_state::<RailState>() else {
                return;
            };
            let has_rails = !rails
                .rails
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .is_empty();
            let dirty = {
                let mut dirty = rails.dirty.lock().unwrap_or_else(|p| p.into_inner());
                if !*dirty {
                    if has_rails {
                        dirty = rails
                            .wake
                            .wait_timeout(dirty, interval)
                            .unwrap_or_else(|p| p.into_inner())
                            .0;
                    } else {
                        while !*dirty {
                            dirty = rails.wake.wait(dirty).unwrap_or_else(|p| p.into_inner());
                        }
                    }
                }
                std::mem::replace(&mut *dirty, false)
            };
            // Screens plugged in or out (or rescaled) move the rails even when no note changes
            let layout_due = has_rails && last_layout_check.elapsed() >= MONITOR_CACHE_TTL;
            if dirty || layout_due {
                sync_rails(&app);
                last_layout_check = Instant::now();
            }
            interval = if poll_cursor(&app) {
                CURSOR_POLL_NEAR
            } else {
                CURSOR_POLL_FAR
            };
        }
    });
}

fn rail_label(side: DockSide, monitor: &Monitor) -> String {
    format!(
        "{RAIL_LABEL_PREFIX}{}-{}_{}",
        side.as_str(),
        monitor.position().x,
        monitor.position().y
    )
}

/// The monitor a docked tab sits on: the one containing the tab's centre, else the primary.
fn monitor_for_tab(monitors: &[Monitor], primary: Option<&Monitor>, tab: &DockedTab) -> Option<Monitor> {
    let cx = tab.x + DOCK_WIDTH * 0.5;
    let cy = tab.y + DOCK_HEIGHT * 0.5;
    monitors
        .iter()
        .find(|m| {
            let (mx, my, mw, mh) = monitor_logical_rect(m);
            cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
        })
        .or(primary)
        .or_else(|| monitors.first())
        .cloned()
}

fn clamp_tab_y(relative_y: f64, monitor_height: f64) -> f64 {
    let max = (monitor_height - DOCK_HEIGHT - DOCK_EDGE_MARGIN).max(DOCK_EDGE_MARGIN);
    relative_y.clamp(DOCK_EDGE_MARGIN, max)
}

fn sync_rails(app: &AppHandle) {
    let (Some(rails), Some(state)) = (app.try_state::<RailState>(), app.try_state::<AppState>())
    else {
        return;
    };

    // 1. Which tabs to draw: opened-out notes have their own window, "hide all" hides tabs
    let hidden = rails.hidden_snapshot();
    let tabs: Vec<DockedTab> = state
        .db
        .list_docked_tabs()
        .unwrap_or_default()
        .into_iter()
        .filter(|tab| !state.is_dock_open(&tab.id) && !hidden.contains(&tab.id))
        .collect();
    let (monitors, primary, layout_changed) = cached_monitors(app, &rails);

    // Most syncs come from typing in some note: nothing about the tabs or screens changed
    let unchanged = !layout_changed
        && rails
            .last_tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            == Some(&tabs)
        && all_rails_present(app, &rails);
    if unchanged {
        return;
    }
    *rails.last_tabs.lock().unwrap_or_else(|p| p.into_inner()) = Some(tabs.clone());

    // 2. Work out which rails should exist and what they show
    let mut wanted: HashMap<String, RailEntry> = HashMap::new();
    {
        for tab in tabs {
            let Some(monitor) = monitor_for_tab(&monitors, primary.as_ref(), &tab) else {
                continue;
            };
            let (_, my, _, mh) = monitor_logical_rect(&monitor);
            let label = rail_label(tab.side, &monitor);
            let entry = wanted.entry(label).or_insert_with(|| {
                let scale = monitor.scale_factor();
                let phys_w = (DOCK_WIDTH * scale).round().max(1.0) as u32;
                let phys_x = match tab.side {
                    DockSide::Left => monitor.position().x,
                    DockSide::Right => {
                        monitor.position().x + monitor.size().width as i32 - phys_w as i32
                    }
                };
                RailEntry {
                    side: tab.side,
                    monitor_top: my,
                    monitor_height: mh,
                    phys_x,
                    phys_y: monitor.position().y,
                    phys_w,
                    phys_h: monitor.size().height,
                    scale,
                    tabs: Vec::new(),
                    interacting: false,
                    accepting_cursor: false,
                }
            });
            entry.tabs.push(RailTab {
                id: tab.id,
                title: tab.title,
                color: tab.color,
                opacity: tab.opacity,
                y: clamp_tab_y(tab.y - my, mh),
            });
        }
    }

    // 3. Swap the registry first, so a rail that is still loading finds its tabs
    let previous = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        for (label, entry) in wanted.iter_mut() {
            if let Some(old) = registry.get(label) {
                entry.interacting = old.interacting;
                entry.accepting_cursor = old.accepting_cursor;
            }
        }
        std::mem::replace(&mut *registry, wanted.clone())
    };

    // 4. Window work happens without holding any lock
    for (label, window) in app.webview_windows() {
        if label.starts_with(RAIL_LABEL_PREFIX) && !wanted.contains_key(&label) {
            let _ = window.destroy();
        }
    }

    for (label, entry) in &wanted {
        let old = previous.get(label);
        match app.get_webview_window(label) {
            Some(window) => {
                let moved = old.map_or(true, |o| {
                    (o.phys_x, o.phys_y, o.phys_w, o.phys_h)
                        != (entry.phys_x, entry.phys_y, entry.phys_w, entry.phys_h)
                });
                if moved {
                    place_rail(&window, entry);
                }
                if old.map_or(true, |o| o.tabs != entry.tabs || o.side != entry.side) {
                    let _ = app.emit_to(label.clone(), "rail:updated", entry.snapshot());
                }
            }
            None => create_rail(app, label, entry),
        }
    }
}

/// Monitor layout, re-read at most every few seconds. The flag says the layout changed
/// (a screen was plugged in or out, moved, or rescaled) since it was last read.
fn cached_monitors(app: &AppHandle, rails: &RailState) -> (Vec<Monitor>, Option<Monitor>, bool) {
    let mut cache = rails.monitor_cache.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(c) = cache.as_ref() {
        if c.fetched.elapsed() < MONITOR_CACHE_TTL {
            return (c.monitors.clone(), c.primary.clone(), false);
        }
    }
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();
    let layout = monitor_layout(&monitors);
    let changed = cache.as_ref().map_or(true, |c| c.layout != layout);
    *cache = Some(MonitorCache {
        monitors: monitors.clone(),
        primary: primary.clone(),
        layout,
        fetched: Instant::now(),
    });
    (monitors, primary, changed)
}

/// Every registered rail has its window (a failed creation is retried on the next sync).
fn all_rails_present(app: &AppHandle, rails: &RailState) -> bool {
    let labels: Vec<String> = rails
        .rails
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .keys()
        .cloned()
        .collect();
    labels.iter().all(|label| app.get_webview_window(label).is_some())
}

fn place_rail(window: &tauri::WebviewWindow, entry: &RailEntry) {
    let _ = window.set_size(Size::Physical(PhysicalSize::new(entry.phys_w, entry.phys_h)));
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(
        entry.phys_x,
        entry.phys_y,
    )));
}

fn create_rail(app: &AppHandle, label: &str, entry: &RailEntry) {
    let url = WebviewUrl::App(format!("rail.html?side={}", entry.side.as_str()).into());
    let built = WebviewWindowBuilder::new(app, label, url)
        .title("Stash")
        .inner_size(DOCK_WIDTH, entry.monitor_height)
        .position(entry.phys_x as f64 / entry.scale, entry.monitor_top)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .resizable(false)
        .focused(false)
        .visible(true)
        .build();
    if let Ok(window) = built {
        // Physical placement is exact on mixed-DPI setups; clicks pass through until hovered
        place_rail(&window, entry);
        let _ = window.set_ignore_cursor_events(true);
    }
}

/// Switches each rail's click-through under the cursor. Returns whether the pointer is
/// near a rail (or a rail is busy), so the next check comes sooner.
fn poll_cursor(app: &AppHandle) -> bool {
    let Some(rails) = app.try_state::<RailState>() else {
        return false;
    };
    if rails
        .rails
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .is_empty()
    {
        return false;
    }
    let Ok(cursor) = app.cursor_position() else {
        return false;
    };
    let (near, changes) = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let near = registry
            .values()
            .any(|entry| entry.interacting || entry.accepting_cursor || entry.is_near(cursor.x));
        let changes: Vec<(String, bool)> = registry
            .iter_mut()
            .filter_map(|(label, entry)| {
                let accept = entry.interacting || entry.hit(cursor.x, cursor.y);
                if accept != entry.accepting_cursor {
                    entry.accepting_cursor = accept;
                    Some((label.clone(), accept))
                } else {
                    None
                }
            })
            .collect();
        (near, changes)
    };
    for (label, accept) in changes {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.set_ignore_cursor_events(!accept);
        }
    }
    near
}

/// The tabs a rail window shows (it asks once on load, then listens for `rail:updated`).
pub fn rail_snapshot(app: &AppHandle, label: &str) -> Option<RailSnapshot> {
    let rails = app.try_state::<RailState>()?;
    let registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
    registry.get(label).map(RailEntry::snapshot)
}

/// While a tab is dragged its rail keeps the mouse even when the pointer leaves the tab.
pub fn set_rail_interacting(app: &AppHandle, label: &str, active: bool) {
    let Some(rails) = app.try_state::<RailState>() else {
        return;
    };
    let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(entry) = registry.get_mut(label) {
        entry.interacting = active;
    }
}

/// Saves a tab's new place along its edge (`y` is relative to the rail top, logical px).
pub fn move_rail_tab(app: &AppHandle, label: &str, note_id: &str, y: f64) -> Result<(), String> {
    let rails = app
        .try_state::<RailState>()
        .ok_or_else(|| "Rails are not ready".to_string())?;
    let (top, relative) = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let entry = registry
            .get_mut(label)
            .ok_or_else(|| "Rail not found".to_string())?;
        let relative = clamp_tab_y(y, entry.monitor_height);
        if let Some(tab) = entry.tabs.iter_mut().find(|t| t.id == note_id) {
            tab.y = relative;
        }
        (entry.monitor_top, relative)
    };

    let state = app.state::<AppState>();
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;
    if record.window.dock_side.is_none() {
        return Ok(());
    }
    record.window.y = top + relative;
    state.db.update_window_state(note_id, &record.window)?;
    request_sync(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tabs: Vec<f64>) -> RailEntry {
        RailEntry {
            side: DockSide::Right,
            monitor_top: 0.0,
            monitor_height: 1000.0,
            phys_x: 1900,
            phys_y: 0,
            phys_w: 63,
            phys_h: 1500,
            scale: 1.5,
            tabs: tabs
                .into_iter()
                .enumerate()
                .map(|(i, y)| RailTab {
                    id: format!("n{i}"),
                    title: String::new(),
                    color: "amber".into(),
                    opacity: 0.9,
                    y,
                })
                .collect(),
            interacting: false,
            accepting_cursor: false,
        }
    }

    #[test]
    fn hit_test_covers_only_the_tabs_in_physical_pixels() {
        let rail = entry(vec![100.0]);
        // Tab spans y 150..444 physical (100 * 1.5, height 196 * 1.5)
        assert!(rail.hit(1910.0, 150.0));
        assert!(rail.hit(1962.0, 443.0));
        assert!(!rail.hit(1910.0, 149.0));
        assert!(!rail.hit(1910.0, 444.0));
        assert!(!rail.hit(1899.0, 200.0));
        assert!(!rail.hit(1963.0, 200.0));
        assert!(!entry(vec![]).hit(1910.0, 200.0));
    }

    #[test]
    fn hide_all_hides_only_the_tabs_it_saw() {
        let rails = RailState::default();
        rails.hide_tabs(vec!["a".into(), "b".into()]);
        rails.unhide("a");
        let hidden = rails.hidden_snapshot();
        assert!(!hidden.contains("a"));
        assert!(hidden.contains("b"));
        // A note docked after "hide all" was never hidden
        assert!(!hidden.contains("c"));
        rails.unhide_all();
        assert!(rails.hidden_snapshot().is_empty());
    }

    #[test]
    fn cursor_counts_as_near_within_the_band_beside_a_rail() {
        let rail = entry(vec![100.0]);
        assert!(rail.is_near(1900.0 - NEAR_RAIL_DISTANCE));
        assert!(rail.is_near(1950.0));
        assert!(!rail.is_near(1900.0 - NEAR_RAIL_DISTANCE - 1.0));
    }

    #[test]
    fn tab_y_is_kept_clear_of_the_screen_ends() {
        assert_eq!(clamp_tab_y(0.0, 1000.0), DOCK_EDGE_MARGIN);
        assert_eq!(clamp_tab_y(300.0, 1000.0), 300.0);
        assert_eq!(clamp_tab_y(990.0, 1000.0), 1000.0 - DOCK_HEIGHT - DOCK_EDGE_MARGIN);
        // A screen too short for the margins pins tabs to the top margin
        assert_eq!(clamp_tab_y(500.0, 200.0), DOCK_EDGE_MARGIN);
    }
}
