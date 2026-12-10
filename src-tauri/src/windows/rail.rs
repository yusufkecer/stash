//! Edge rails: every tucked edge tab is drawn by one shared window per screen edge.
//!
//! A docked note only has a window of its own while it is opened out beside its edge.
//! Tucked tabs live on a rail: a transparent, always-on-top strip along the whole edge
//! (as tall as the monitor on the sides, as wide as it on top).
//! The rail ignores the mouse (clicks pass through to whatever is underneath) except while
//! the pointer is over one of its tabs, which a small background loop checks every 40 ms.
//! One rail costs one WebView no matter how many tabs it shows.

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
#[cfg(target_os = "macos")]
use tauri::{LogicalPosition, LogicalSize};
#[cfg(not(target_os = "macos"))]
use tauri::{PhysicalPosition, PhysicalSize};
use tauri::{AppHandle, Emitter, Manager, Monitor, Position, Size, WebviewUrl};

use super::{
    monitor_full_logical_rect, monitor_logical_rect, schedule_reveal_fallback, tab_size,
    DOCK_HEIGHT, DOCK_WIDTH,
};
use crate::models::{DockSide, DockedTab};
use crate::state::AppState;

pub const RAIL_LABEL_PREFIX: &str = "rail-";
/// Free space kept between edge tabs and the screen corners (same clamp as docking uses).
pub const DOCK_EDGE_MARGIN: f64 = 48.0;
/// Cursor checks: often while the pointer is near a rail, rarely while it is far away.
const CURSOR_POLL_NEAR: Duration = Duration::from_millis(40);
const CURSOR_POLL_FAR: Duration = Duration::from_millis(150);
/// Space left between a tab moved aside and the open note it makes way for, logical px.
const TAB_GAP: f64 = 6.0;
/// "Near" = within this many physical px of a rail, measured away from its edge.
const NEAR_RAIL_DISTANCE: f64 = 300.0;
/// Monitor layout is re-read at most this often (it costs a main-thread round trip).
const MONITOR_CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RailTab {
    pub id: String,
    pub title: String,
    pub color: String,
    pub opacity: f64,
    /// A reminder is set and has not fired yet (the tab shows a small bell).
    pub has_reminder: bool,
    /// Start of the tab along its edge, logical px from the rail start (the monitor's top
    /// on the sides, its left end on top).
    pub offset: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RailSnapshot {
    pub side: DockSide,
    pub tabs: Vec<RailTab>,
}

#[derive(Debug, Clone)]
struct RailEntry {
    side: DockSide,
    /// Where the edge starts and how long it is, logical px (the monitor's top and height on
    /// the sides, its left and width on top). Tab offsets are relative to this start.
    edge_start: f64,
    edge_length: f64,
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

    fn is_near(&self, x: f64, y: f64) -> bool {
        let (pos, start, thickness) = match self.side {
            DockSide::Top => (y, self.phys_y as f64, self.phys_h as f64),
            DockSide::Left | DockSide::Right => (x, self.phys_x as f64, self.phys_w as f64),
        };
        pos >= start - NEAR_RAIL_DISTANCE && pos < start + thickness + NEAR_RAIL_DISTANCE
    }

    /// Screen rect (physical px) of a tab at `offset` along this rail.
    fn tab_rect(&self, offset: f64) -> PhysRect {
        let start = offset * self.scale;
        let len = DOCK_HEIGHT * self.scale;
        match self.side {
            DockSide::Top => PhysRect {
                x: self.phys_x as f64 + start,
                y: self.phys_y as f64,
                w: len,
                h: self.phys_h as f64,
            },
            DockSide::Left | DockSide::Right => PhysRect {
                x: self.phys_x as f64,
                y: self.phys_y as f64 + start,
                w: self.phys_w as f64,
                h: len,
            },
        }
    }

    /// Where a tab whose place is `offset` is drawn so no note opened out over this rail
    /// hides it: at `offset` when nothing covers it, otherwise just past the nearest
    /// covering note along the edge (so another note on the edge can still be opened).
    /// None when there is no free place on the edge.
    fn uncovered_offset(&self, offset: f64, open: &[PhysRect]) -> Option<f64> {
        let covered = |o: f64| {
            let rect = self.tab_rect(o);
            open.iter().any(|note| note.overlaps(&rect))
        };
        if !covered(offset) {
            return Some(offset);
        }
        let rail_start = match self.side {
            DockSide::Top => self.phys_x as f64,
            DockSide::Left | DockSide::Right => self.phys_y as f64,
        };
        let mut candidates: Vec<f64> = open
            .iter()
            .flat_map(|note| {
                let (start, len) = match self.side {
                    DockSide::Top => (note.x, note.w),
                    DockSide::Left | DockSide::Right => (note.y, note.h),
                };
                [
                    (start + len - rail_start) / self.scale + TAB_GAP,
                    (start - rail_start) / self.scale - DOCK_HEIGHT - TAB_GAP,
                ]
            })
            .filter(|o| clamp_tab_offset(*o, self.edge_length) == *o)
            .collect();
        candidates.sort_by(|a, b| {
            (a - offset)
                .abs()
                .partial_cmp(&(b - offset).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.into_iter().find(|o| !covered(*o))
    }

    fn hit(&self, x: f64, y: f64) -> bool {
        let inside_rail = x >= self.phys_x as f64
            && x < self.phys_x as f64 + self.phys_w as f64
            && y >= self.phys_y as f64
            && y < self.phys_y as f64 + self.phys_h as f64;
        if !inside_rail {
            return false;
        }
        // Distance along the edge from the rail's start, physical px
        let along = match self.side {
            DockSide::Top => x - self.phys_x as f64,
            DockSide::Left | DockSide::Right => y - self.phys_y as f64,
        };
        let tab_len = DOCK_HEIGHT * self.scale;
        self.tabs.iter().any(|tab| {
            let start = tab.offset * self.scale;
            along >= start && along < start + tab_len
        })
    }
}

/// A screen rectangle in physical px.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PhysRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl PhysRect {
    fn overlaps(&self, other: &PhysRect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

/// Converts a macOS `app.cursor_position()` coordinate (scaled by the *primary* monitor's scale
/// factor by `tao`) into the physical coordinate space of a rail whose monitor has `entry_scale`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn rescale_macos_cursor(
    cursor_x: f64,
    cursor_y: f64,
    primary_scale: f64,
    entry_scale: f64,
) -> (f64, f64) {
    let ratio = entry_scale / primary_scale.max(0.1);
    (cursor_x * ratio, cursor_y * ratio)
}

/// Converts a window's physical rect (scaled by `from_scale`) into a rail's physical coordinate
/// space (`to_scale`) on macOS mixed-DPI setups so windows on a 2x Retina display cannot falsely
/// overlap a rail on a 1x external display.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn rescale_rect_for_scale(rect: PhysRect, from_scale: f64, to_scale: f64) -> PhysRect {
    let ratio = to_scale / from_scale.max(0.1);
    PhysRect {
        x: rect.x * ratio,
        y: rect.y * ratio,
        w: rect.w * ratio,
        h: rect.h * ratio,
    }
}

struct MonitorCache {
    monitors: Vec<Monitor>,
    primary: Option<Monitor>,
    /// Work-area position, size and scale of every monitor: tells a real layout or taskbar/Dock change apart.
    layout: Vec<(i32, i32, u32, u32, u64)>,
    fetched: Instant,
}

fn monitor_layout(monitors: &[Monitor]) -> Vec<(i32, i32, u32, u32, u64)> {
    monitors
        .iter()
        .map(|m| {
            let work = m.work_area();
            (
                work.position.x,
                work.position.y,
                work.size.width,
                work.size.height,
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
    /// The tabs the rails were last built from (and whether each note was opened out):
    /// an unchanged list skips the rebuild.
    last_tabs: Mutex<Option<Vec<(DockedTab, bool)>>>,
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

/// After a docked note's window is shown: syncs now, and again once the window really is
/// visible. A window shown from a background thread only reports itself visible once the
/// main thread has run the show (later on a busy machine), and until then its tab would
/// stay on the rail (over the open note).
pub fn request_sync_after_show(app: &AppHandle, label: &str) {
    request_sync(app);
    let handle = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        const STEP_MS: u64 = 40;
        const GIVE_UP_MS: u64 = 3000;
        let mut waited = 0;
        while waited < GIVE_UP_MS {
            std::thread::sleep(Duration::from_millis(STEP_MS));
            waited += STEP_MS;
            match handle.get_webview_window(&label) {
                Some(win) if !win.is_visible().unwrap_or(true) => continue,
                // On screen (or gone): one last sync settles its tab
                _ => break,
            }
        }
        request_sync(&handle);
    });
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

/// Builds a rail window label for a monitor origin.
/// On macOS, `tao` reports each monitor's `position()` scaled by *that monitor's own* scale
/// factor, so two mixed-DPI displays (e.g. `1440@2x` and `2880@1x`) share the same physical
/// `pos.x = 2880`. Dividing by `scale` recovers the unique AppKit logical origin.
fn rail_label_for_origin(
    side: DockSide,
    pos_x: i32,
    pos_y: i32,
    scale: f64,
    use_logical_origin: bool,
) -> String {
    let (ox, oy) = if use_logical_origin {
        let scale = scale.max(0.1);
        (
            (pos_x as f64 / scale).round() as i64,
            (pos_y as f64 / scale).round() as i64,
        )
    } else {
        (pos_x as i64, pos_y as i64)
    };
    format!("{RAIL_LABEL_PREFIX}{}-{ox}_{oy}", side.as_str())
}

fn rail_label(side: DockSide, monitor: &Monitor) -> String {
    let pos = monitor.position();
    rail_label_for_origin(
        side,
        pos.x,
        pos.y,
        monitor.scale_factor(),
        cfg!(target_os = "macos"),
    )
}

/// Finds the index of the monitor whose full logical bounds contain the tab's centre.
fn monitor_index_for_tab(
    full_rects: &[(f64, f64, f64, f64)],
    side: DockSide,
    x: f64,
    y: f64,
) -> Option<usize> {
    let (tab_w, tab_h) = tab_size(side);
    let cx = x + tab_w * 0.5;
    let cy = y + tab_h * 0.5;
    full_rects.iter().position(|&(mx, my, mw, mh)| {
        cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
    })
}

/// The monitor a docked tab sits on: the one whose full logical bounds contain the tab's centre,
/// else the primary. Using full bounds avoids teleporting a tab sitting inside a secondary
/// monitor's menu bar / Dock / taskbar strip onto the primary monitor.
fn monitor_for_tab(monitors: &[Monitor], primary: Option<&Monitor>, tab: &DockedTab) -> Option<Monitor> {
    let full_rects: Vec<_> = monitors.iter().map(monitor_full_logical_rect).collect();
    monitor_index_for_tab(&full_rects, tab.side, tab.x, tab.y)
        .and_then(|idx| monitors.get(idx))
        .or(primary)
        .or_else(|| monitors.first())
        .cloned()
}

fn clamp_tab_offset(offset: f64, edge_length: f64) -> f64 {
    let max = (edge_length - DOCK_HEIGHT - DOCK_EDGE_MARGIN).max(DOCK_EDGE_MARGIN);
    offset.clamp(DOCK_EDGE_MARGIN, max)
}

fn sync_rails(app: &AppHandle) {
    let (Some(rails), Some(state)) = (app.try_state::<RailState>(), app.try_state::<AppState>())
    else {
        return;
    };

    // 1. Docked notes on screen ("hide all" hides tabs). An opened-out note keeps its edge's
    // rail alive (so opening and tucking never recreate it) but draws no tab: its own
    // window stands in for the tab.
    let hidden = rails.hidden_snapshot();
    let tabs: Vec<(DockedTab, bool)> = state
        .db
        .list_docked_tabs()
        .unwrap_or_default()
        .into_iter()
        .filter(|tab| !hidden.contains(&tab.id))
        .map(|tab| {
            // Opened out only once its window is actually showing: until then the tab stays,
            // so opening a note never leaves a moment with neither tab nor note
            let open = state.is_dock_open(&tab.id)
                && app
                    .get_webview_window(&super::note_window_label(&tab.id))
                    .and_then(|win| win.is_visible().ok())
                    .unwrap_or(false);
            (tab, open)
        })
        .collect();
    let (monitors, primary, layout_changed) = cached_monitors(app, &rails);

    // Most syncs come from typing in some note: nothing about the tabs or screens changed
    // (an opened-out note never moves, so the tab list also settles which tabs it covers)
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

    // Screen rects (physical px) of the notes opened out beside an edge: a tab under one of
    // them is not drawn and takes no clicks (the rail is always on top, so a covered tab
    // would show over the note and catch clicks meant for it)
    let open_rects: Vec<(PhysRect, f64)> = tabs
        .iter()
        .filter(|(_, open)| *open)
        .filter_map(|(tab, _)| {
            let win = app.get_webview_window(&super::note_window_label(&tab.id))?;
            let pos = win.outer_position().ok()?;
            let size = win.outer_size().ok()?;
            let win_scale = win.scale_factor().unwrap_or(1.0);
            Some((
                PhysRect {
                    x: pos.x as f64,
                    y: pos.y as f64,
                    w: size.width as f64,
                    h: size.height as f64,
                },
                win_scale,
            ))
        })
        .collect();

    let open_rects_for_entry = |entry_scale: f64| -> Vec<PhysRect> {
        open_rects
            .iter()
            .map(|(rect, win_scale)| {
                #[cfg(target_os = "macos")]
                {
                    rescale_rect_for_scale(*rect, *win_scale, entry_scale)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = (win_scale, entry_scale);
                    *rect
                }
            })
            .collect()
    };

    // 2. Work out which rails should exist and what they show
    let mut wanted: HashMap<String, RailEntry> = HashMap::new();
    // Tabs under an open note, placed once every uncovered tab has its place
    let mut covered: Vec<(String, RailTab)> = Vec::new();
    {
        for (tab, opened_out) in tabs {
            let Some(monitor) = monitor_for_tab(&monitors, primary.as_ref(), &tab) else {
                continue;
            };
            let (mx, my, mw, mh) = monitor_logical_rect(&monitor);
            let (edge_start, edge_length, tab_along) = match tab.side {
                DockSide::Top => (mx, mw, tab.x),
                DockSide::Left | DockSide::Right => (my, mh, tab.y),
            };
            let label = rail_label(tab.side, &monitor);
            let entry = wanted.entry(label.clone()).or_insert_with(|| {
                let scale = monitor.scale_factor();
                let thickness = (DOCK_WIDTH * scale).round().max(1.0) as u32;
                let work = monitor.work_area();
                let (mon_x, mon_y) = (work.position.x, work.position.y);
                let (mon_w, mon_h) = (work.size.width, work.size.height);
                let (phys_x, phys_y, phys_w, phys_h) = match tab.side {
                    DockSide::Left => (mon_x, mon_y, thickness, mon_h),
                    DockSide::Right => (mon_x + mon_w as i32 - thickness as i32, mon_y, thickness, mon_h),
                    DockSide::Top => (mon_x, mon_y, mon_w, thickness),
                };
                RailEntry {
                    side: tab.side,
                    edge_start,
                    edge_length,
                    phys_x,
                    phys_y,
                    phys_w,
                    phys_h,
                    scale,
                    tabs: Vec::new(),
                    interacting: false,
                    accepting_cursor: false,
                }
            });
            if opened_out {
                continue;
            }
            let offset = clamp_tab_offset(tab_along - edge_start, edge_length);
            let rail_tab = RailTab {
                id: tab.id,
                title: tab.title,
                color: tab.color,
                opacity: tab.opacity,
                has_reminder: tab.has_reminder,
                offset,
            };
            let rect = entry.tab_rect(offset);
            let entry_open = open_rects_for_entry(entry.scale);
            if entry_open.iter().any(|note| note.overlaps(&rect)) {
                covered.push((label, rail_tab));
            } else {
                entry.tabs.push(rail_tab);
            }
        }
        // A tab under an open note is moved just past it, clear of the other tabs too (the
        // rail is always on top: a covered tab would show over the note and catch its clicks)
        for (label, mut tab) in covered {
            let Some(entry) = wanted.get_mut(&label) else {
                continue;
            };
            let mut blockers = open_rects_for_entry(entry.scale);
            blockers.extend(entry.tabs.iter().map(|placed| entry.tab_rect(placed.offset)));
            if let Some(offset) = entry.uncovered_offset(tab.offset, &blockers) {
                tab.offset = offset;
                entry.tabs.push(tab);
            }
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
    #[cfg(target_os = "macos")]
    {
        // On macOS, AppKit uses unified logical points across mixed-DPI displays; passing
        // Physical coords would convert using the window's *current* screen scale factor.
        let lw = entry.phys_w as f64 / entry.scale;
        let lh = entry.phys_h as f64 / entry.scale;
        let lx = entry.phys_x as f64 / entry.scale;
        let ly = entry.phys_y as f64 / entry.scale;
        let _ = window.set_size(Size::Logical(LogicalSize::new(lw, lh)));
        let _ = window.set_position(Position::Logical(LogicalPosition::new(lx, ly)));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.set_size(Size::Physical(PhysicalSize::new(entry.phys_w, entry.phys_h)));
        let _ = window.set_position(Position::Physical(PhysicalPosition::new(
            entry.phys_x,
            entry.phys_y,
        )));
    }
}

fn create_rail(app: &AppHandle, label: &str, entry: &RailEntry) {
    let url = WebviewUrl::App(format!("rail.html?side={}", entry.side.as_str()).into());
    let built = super::stash_window_builder(app, label, url)
        .title("Stash")
        .inner_size(entry.phys_w as f64 / entry.scale, entry.phys_h as f64 / entry.scale)
        .position(entry.phys_x as f64 / entry.scale, entry.phys_y as f64 / entry.scale)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .resizable(false)
        .focused(false)
        // Hidden until its page has painted: a fresh WebView is white for a moment, which
        // would flash a white strip down the screen edge
        .visible(false)
        .build();
    if let Ok(window) = built {
        // Physical placement on Windows/Linux (logical on macOS) is exact on mixed-DPI setups;
        // clicks pass through until hovered
        place_rail(&window, entry);
        #[cfg(target_os = "macos")]
        let _ = window.set_visible_on_all_workspaces(true);
        // Windows' own show animation zoomed the whole edge-long strip from the screen's
        // middle, so a first tab grew and slid sideways; tabs slide out of the edge instead
        super::set_window_transitions(&window, false);
        let _ = window.set_ignore_cursor_events(true);
        schedule_reveal_fallback(app, label.to_string(), false);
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
    #[cfg(target_os = "macos")]
    let primary_scale = rails
        .monitor_cache
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|c| c.primary.as_ref())
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);

    let (near, changes) = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let near = registry.values().any(|entry| {
            #[cfg(target_os = "macos")]
            let (cx, cy) = rescale_macos_cursor(cursor.x, cursor.y, primary_scale, entry.scale);
            #[cfg(not(target_os = "macos"))]
            let (cx, cy) = (cursor.x, cursor.y);
            entry.interacting || entry.accepting_cursor || entry.is_near(cx, cy)
        });
        let changes: Vec<(String, bool)> = registry
            .iter_mut()
            .filter_map(|(label, entry)| {
                #[cfg(target_os = "macos")]
                let (cx, cy) = rescale_macos_cursor(cursor.x, cursor.y, primary_scale, entry.scale);
                #[cfg(not(target_os = "macos"))]
                let (cx, cy) = (cursor.x, cursor.y);
                let accept = entry.interacting || entry.hit(cx, cy);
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

/// Saves a tab's new place along its edge (`offset` from the rail start, logical px).
pub fn move_rail_tab(
    app: &AppHandle,
    label: &str,
    note_id: &str,
    offset: f64,
) -> Result<(), String> {
    let rails = app
        .try_state::<RailState>()
        .ok_or_else(|| "Rails are not ready".to_string())?;
    let (side, start, clamped) = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let entry = registry
            .get_mut(label)
            .ok_or_else(|| "Rail not found".to_string())?;
        let clamped = clamp_tab_offset(offset, entry.edge_length);
        if let Some(tab) = entry.tabs.iter_mut().find(|t| t.id == note_id) {
            tab.offset = clamped;
        }
        (entry.side, entry.edge_start, clamped)
    };

    let state = app.state::<AppState>();
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;
    if record.window.dock_side.is_none() {
        return Ok(());
    }
    match side {
        DockSide::Top => record.window.x = start + clamped,
        DockSide::Left | DockSide::Right => record.window.y = start + clamped,
    }
    state.db.update_window_state(note_id, &record.window)?;
    request_sync(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_under_an_open_note_are_detected_on_every_edge() {
        let right = RailEntry {
            side: DockSide::Right,
            edge_start: 0.0,
            edge_length: 1080.0,
            phys_x: 1890,
            phys_y: 0,
            phys_w: 30,
            phys_h: 1080,
            scale: 1.0,
            tabs: Vec::new(),
            interacting: false,
            accepting_cursor: false,
        };
        // A note opened at the right edge from y 100 to 500
        let note = PhysRect { x: 1600.0, y: 100.0, w: 320.0, h: 400.0 };
        assert!(note.overlaps(&right.tab_rect(120.0)));
        assert!(note.overlaps(&right.tab_rect(400.0)));
        assert!(!note.overlaps(&right.tab_rect(520.0)));

        let top = RailEntry {
            side: DockSide::Top,
            edge_start: 0.0,
            edge_length: 1920.0,
            phys_x: 0,
            phys_y: 0,
            phys_w: 1920,
            phys_h: 30,
            scale: 1.0,
            tabs: Vec::new(),
            interacting: false,
            accepting_cursor: false,
        };
        // The same note reaches the top-right corner region only below the top rail
        assert!(!note.overlaps(&top.tab_rect(1700.0)));
        let top_note = PhysRect { x: 900.0, y: 0.0, w: 320.0, h: 400.0 };
        assert!(top_note.overlaps(&top.tab_rect(1000.0)));
        assert!(!top_note.overlaps(&top.tab_rect(1300.0)));
        // A top note in the right corner covers the right rail's highest tab
        let corner = PhysRect { x: 1600.0, y: 0.0, w: 320.0, h: 400.0 };
        assert!(corner.overlaps(&right.tab_rect(48.0)));

        // A covered tab moves just past the open note, so its own note can still be opened
        let open = [PhysRect { x: 45.0, y: 0.0, w: 355.0, h: 340.0 }];
        assert_eq!(top.uncovered_offset(360.0, &open), Some(400.0 + TAB_GAP));
        assert_eq!(top.uncovered_offset(900.0, &open), Some(900.0));
        // Down a side, with no room below the note it goes above it
        let low = [PhysRect { x: 1600.0, y: 700.0, w: 320.0, h: 380.0 }];
        assert_eq!(
            right.uncovered_offset(800.0, &low),
            Some(700.0 - DOCK_HEIGHT - TAB_GAP)
        );
        // Nowhere left on the edge: the tab is not drawn
        let full = [PhysRect { x: 1600.0, y: 0.0, w: 320.0, h: 1080.0 }];
        assert_eq!(right.uncovered_offset(500.0, &full), None);
        // A tab already moved beside the note is in the way too: the next one goes past it
        let placed = top.uncovered_offset(360.0, &open).unwrap();
        let blockers = [open[0], top.tab_rect(placed)];
        assert_eq!(
            top.uncovered_offset(380.0, &blockers),
            Some(placed + DOCK_HEIGHT + TAB_GAP)
        );
    }

    fn entry(side: DockSide, tabs: Vec<f64>) -> RailEntry {
        let (phys_x, phys_y, phys_w, phys_h) = match side {
            DockSide::Top => (0, 0, 3000, 45),
            _ => (1900, 0, 45, 1500),
        };
        RailEntry {
            side,
            edge_start: 0.0,
            edge_length: 1000.0,
            phys_x,
            phys_y,
            phys_w,
            phys_h,
            scale: 1.5,
            tabs: tabs
                .into_iter()
                .enumerate()
                .map(|(i, offset)| RailTab {
                    id: format!("n{i}"),
                    title: String::new(),
                    color: "amber".into(),
                    opacity: 0.9,
                    has_reminder: false,
                    offset,
                })
                .collect(),
            interacting: false,
            accepting_cursor: false,
        }
    }

    #[test]
    fn hit_test_covers_only_the_tabs_in_physical_pixels() {
        let rail = entry(DockSide::Right, vec![100.0]);
        // Tab spans y 150..348 physical (100 * 1.5, length 132 * 1.5), x 1900..1945
        assert!(rail.hit(1910.0, 150.0));
        assert!(rail.hit(1944.0, 347.0));
        assert!(!rail.hit(1910.0, 149.0));
        assert!(!rail.hit(1910.0, 348.0));
        assert!(!rail.hit(1899.0, 200.0));
        assert!(!rail.hit(1945.0, 200.0));
        assert!(!entry(DockSide::Right, vec![]).hit(1910.0, 200.0));
    }

    #[test]
    fn top_rail_tabs_run_along_x() {
        let rail = entry(DockSide::Top, vec![200.0]);
        // Tab spans x 300..498 physical, y 0..45
        assert!(rail.hit(300.0, 10.0));
        assert!(rail.hit(497.0, 44.0));
        assert!(!rail.hit(299.0, 10.0));
        assert!(!rail.hit(400.0, 45.0));
        assert!(rail.is_near(800.0, 45.0 + NEAR_RAIL_DISTANCE - 1.0));
        assert!(!rail.is_near(800.0, 45.0 + NEAR_RAIL_DISTANCE));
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
        let rail = entry(DockSide::Right, vec![100.0]);
        assert!(rail.is_near(1900.0 - NEAR_RAIL_DISTANCE, 0.0));
        assert!(rail.is_near(1930.0, 0.0));
        assert!(!rail.is_near(1900.0 - NEAR_RAIL_DISTANCE - 1.0, 0.0));
    }

    #[test]
    fn tab_offset_is_kept_clear_of_the_screen_corners() {
        assert_eq!(clamp_tab_offset(0.0, 1000.0), DOCK_EDGE_MARGIN);
        assert_eq!(clamp_tab_offset(300.0, 1000.0), 300.0);
        assert_eq!(
            clamp_tab_offset(990.0, 1000.0),
            1000.0 - DOCK_HEIGHT - DOCK_EDGE_MARGIN
        );
        // An edge too short for the margins pins tabs to the first margin
        assert_eq!(clamp_tab_offset(500.0, 200.0), DOCK_EDGE_MARGIN);
    }

    #[test]
    fn macos_mixed_dpi_cursor_and_rect_rescaling_match_secondary_monitor_rail() {
        // Primary Retina display (2x): logical 0..1440 x 0..900
        // Secondary external display (1x): logical 1440..3360 x 25..1080 (below menu bar)
        let secondary_right = RailEntry {
            side: DockSide::Right,
            edge_start: 25.0,
            edge_length: 1055.0,
            phys_x: 3330,
            phys_y: 25,
            phys_w: 30,
            phys_h: 1055,
            scale: 1.0,
            tabs: vec![RailTab {
                id: "sec".into(),
                title: String::new(),
                color: "amber".into(),
                opacity: 0.9,
                has_reminder: false,
                offset: 100.0, // spans y 125..257
            }],
            interacting: false,
            accepting_cursor: false,
        };

        // Cursor at logical (3340, 150) is reported by tao on macOS scaled by primary (2x)
        let (cx, cy) = rescale_macos_cursor(3340.0 * 2.0, 150.0 * 2.0, 2.0, secondary_right.scale);
        assert!(secondary_right.hit(cx, cy));
        assert!(secondary_right.is_near(cx, cy));

        // Open note on primary 2x display at logical x=1000..1340 -> physical 2000..2680;
        // rescaled into secondary 1x space it stays at 1000..1340 and does not overlap x=3330.
        let primary_note = PhysRect {
            x: 2000.0,
            y: 200.0,
            w: 680.0,
            h: 740.0,
        };
        let rescaled = rescale_rect_for_scale(primary_note, 2.0, secondary_right.scale);
        assert!(!rescaled.overlaps(&secondary_right.tab_rect(100.0)));
    }

    #[test]
    fn top_rail_respects_work_area_menu_bar_inset_on_retina() {
        // 2x Retina MacBook with a 38pt menu bar / notch -> work_area starts at phys_y = 76
        let top = RailEntry {
            side: DockSide::Top,
            edge_start: 0.0,
            edge_length: 1512.0,
            phys_x: 0,
            phys_y: 76,
            phys_w: 3024,
            phys_h: 60,
            scale: 2.0,
            tabs: vec![RailTab {
                id: "t0".into(),
                title: String::new(),
                color: "sky".into(),
                opacity: 0.9,
                has_reminder: false,
                offset: 100.0, // physical x: 200..464, y: 76..136
            }],
            interacting: false,
            accepting_cursor: false,
        };
        // Inside the menu bar above the rail does NOT hit
        assert!(!top.hit(250.0, 40.0));
        // Inside the rail right below the menu bar DOES hit
        assert!(top.hit(250.0, 76.0));
        assert!(top.hit(463.0, 135.0));
        assert!(!top.hit(250.0, 136.0));
    }

    #[test]
    fn monitor_index_for_tab_preserves_secondary_monitor_in_menu_bar_or_dock_strip() {
        // Primary: full (0, 0, 1440, 900); Secondary: full (1440, 0, 1920, 1080)
        // Secondary's work_area would start at y=38 (menu bar) and end at y=1020 (Dock/taskbar).
        let full_monitors = [(0.0, 0.0, 1440.0, 900.0), (1440.0, 0.0, 1920.0, 1080.0)];

        // Top-docked tab whose legacy y=0 puts its centre at y=15 (inside secondary's menu bar):
        // MUST still resolve to secondary (index 1), not fall back to primary.
        assert_eq!(
            monitor_index_for_tab(&full_monitors, DockSide::Top, 1600.0, 0.0),
            Some(1)
        );

        // Right-docked tab whose saved y places its centre in secondary's bottom Dock/taskbar strip:
        assert_eq!(
            monitor_index_for_tab(&full_monitors, DockSide::Right, 3330.0, 960.0),
            Some(1)
        );

        // Tab from a disconnected third monitor falls back to None (caller falls back to primary)
        assert_eq!(
            monitor_index_for_tab(&full_monitors, DockSide::Right, 4000.0, 200.0),
            None
        );
    }

    #[test]
    fn macos_mixed_dpi_monitors_with_same_physical_origin_get_distinct_rail_labels() {
        // Monitor A: logical x=1440 at 2x scale -> tao reports physical pos.x = 2880
        let retina_label = rail_label_for_origin(DockSide::Right, 2880, 0, 2.0, true);
        // Monitor B: logical x=2880 at 1x scale -> tao also reports physical pos.x = 2880
        let standard_label = rail_label_for_origin(DockSide::Right, 2880, 0, 1.0, true);

        assert_eq!(retina_label, "rail-right-1440_0");
        assert_eq!(standard_label, "rail-right-2880_0");
        assert_ne!(retina_label, standard_label);

        // Non-macOS keeps the physical origin unchanged
        assert_eq!(
            rail_label_for_origin(DockSide::Right, 2880, 0, 2.0, false),
            "rail-right-2880_0"
        );
    }
}
