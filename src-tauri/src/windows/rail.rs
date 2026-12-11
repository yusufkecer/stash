//! Edge rails: every tucked edge tab is drawn by one shared window per screen edge.
//!
//! A docked note only has a window of its own while it is opened out beside its edge.
//! Tucked tabs live on a rail: a transparent strip along the whole edge (as tall as the
//! monitor on the sides, as wide as it on top). It stacks like any other window, not on top
//! of them all: a window moved or opened over the edge covers its tabs (as it would a
//! desktop icon), and so does a fullscreen program. A rail comes to the front (without the
//! focus) only when it gains a tab while the user is in Stash, so a note just docked or
//! tucked never vanishes behind another window.
//! The rail's window is shaped to its tabs (a window region): Windows itself sends every
//! click outside them to whatever is underneath, with no cursor polling and no switching of
//! the window's styles. Rails are shown without ever taking the focus.
//! One rail costs one WebView no matter how many tabs it shows.

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Position, Size,
    WebviewUrl, WebviewWindow,
};

use super::{monitor_logical_rect, schedule_reveal_fallback, tab_size, DOCK_HEIGHT, DOCK_WIDTH};
use crate::models::{DockSide, DockedTab};
use crate::state::AppState;

pub const RAIL_LABEL_PREFIX: &str = "rail-";
/// Free space kept between edge tabs and the screen corners (same clamp as docking uses).
pub const DOCK_EDGE_MARGIN: f64 = 48.0;
/// Space left between a tab moved aside and the open note it makes way for, logical px.
const TAB_GAP: f64 = 6.0;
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
    /// A tab is pressed or dragged: the whole rail takes the mouse, not only its tabs.
    interacting: bool,
    /// Tabs at a new place (just arrived, or moved) that the page may not have drawn yet:
    /// left out of the click area until it has (see `rail_painted`).
    unpainted: HashSet<String>,
}

impl RailEntry {
    fn snapshot(&self) -> RailSnapshot {
        RailSnapshot {
            side: self.side,
            tabs: self.tabs.clone(),
        }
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

    /// The parts of the rail window that draw and take clicks, in px from its top-left
    /// corner: its tabs, or None (all of it) while a tab is pressed or dragged along it.
    fn click_area(&self) -> Option<Vec<(i32, i32, i32, i32)>> {
        if self.interacting {
            return None;
        }
        let across = match self.side {
            DockSide::Top => self.phys_h as i32,
            DockSide::Left | DockSide::Right => self.phys_w as i32,
        };
        let rects = self
            .tabs
            .iter()
            .filter(|tab| !self.unpainted.contains(&tab.id))
            .map(|tab| {
                let start = (tab.offset * self.scale).floor() as i32;
                let end = ((tab.offset + DOCK_HEIGHT) * self.scale).ceil() as i32;
                match self.side {
                    DockSide::Top => (start, 0, end, across),
                    DockSide::Left | DockSide::Right => (0, start, across, end),
                }
            })
            .collect();
        Some(rects)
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
    /// Tabs of free notes just docked, held back while their window fades out (see
    /// `hold_tab`), with when the hold ends.
    held_tabs: Mutex<HashMap<String, Instant>>,
    /// Rails just created, still shown whole until their page has been on screen once (see
    /// `create_rail`), by label.
    unprimed: Mutex<HashSet<String>>,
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

    /// The tabs still held back now; the holds that ran out are dropped.
    fn held_snapshot(&self) -> HashSet<String> {
        let now = Instant::now();
        let mut held = self.held_tabs.lock().unwrap_or_else(|p| p.into_inner());
        held.retain(|_, until| *until > now);
        held.keys().cloned().collect()
    }
}

/// How long the tab of a free note just docked waits before it slides out of its edge:
/// as long as Windows takes to fade the note's window out.
const TAB_AFTER_FADE_MS: u64 = 220;

/// Holds back the tab of a free note just docked until its window has faded out. Slid out
/// at once, the tab came out under the fading note, which showed only its tip past the
/// note's corner: a pale dot at the edge.
pub fn hold_tab(app: &AppHandle, note_id: &str) {
    let Some(rails) = app.try_state::<RailState>() else {
        return;
    };
    let wait = Duration::from_millis(TAB_AFTER_FADE_MS);
    rails
        .held_tabs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(note_id.to_string(), Instant::now() + wait);
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        request_sync(&handle);
    });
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
/// thread). While any rail exists it also wakes every few seconds to follow screens being
/// plugged in, moved or rescaled.
pub fn start_rail_loop(app: AppHandle) {
    std::thread::spawn(move || {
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
                            .wait_timeout(dirty, MONITOR_CACHE_TTL)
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
    let (tab_w, tab_h) = tab_size(tab.side);
    let cx = tab.x + tab_w * 0.5;
    let cy = tab.y + tab_h * 0.5;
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
    let held = rails.held_snapshot();
    let tabs: Vec<(DockedTab, bool)> = state
        .db
        .list_docked_tabs()
        .unwrap_or_default()
        .into_iter()
        .filter(|tab| !hidden.contains(&tab.id) && !held.contains(&tab.id))
        .map(|tab| {
            // Opened out only once its window is actually showing: until then the tab stays,
            // so opening a note never leaves a moment with neither tab nor note. A note the
            // user moved on from (behind another program) is still opened out: its tab does
            // not come back beside it
            let label = super::note_window_label(&tab.id);
            let open = state.is_dock_open(&tab.id)
                && app
                    .get_webview_window(&label)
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
    // them is not drawn where it is (it would sit hidden under the note, which stays on top
    // of the rail, out of reach)
    let open_rects: Vec<PhysRect> = tabs
        .iter()
        .filter(|(_, open)| *open)
        .filter_map(|(tab, _)| {
            let win = app.get_webview_window(&super::note_window_label(&tab.id))?;
            let pos = win.outer_position().ok()?;
            let size = win.outer_size().ok()?;
            Some(PhysRect {
                x: pos.x as f64,
                y: pos.y as f64,
                w: size.width as f64,
                h: size.height as f64,
            })
        })
        .collect();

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
                let (mon_x, mon_y) = (monitor.position().x, monitor.position().y);
                let (mon_w, mon_h) = (monitor.size().width, monitor.size().height);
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
                    unpainted: HashSet::new(),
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
            if open_rects.iter().any(|note| note.overlaps(&rect)) {
                covered.push((label, rail_tab));
            } else {
                entry.tabs.push(rail_tab);
            }
        }
        // A tab under an open note is moved just past it, clear of the other tabs too, so it
        // stays in sight and in reach
        for (label, mut tab) in covered {
            let Some(entry) = wanted.get_mut(&label) else {
                continue;
            };
            let mut blockers = open_rects.clone();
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
                // A tab at a place it did not have before is not yet drawn there: until the
                // page has drawn it, that part of the rail stays out of its click area.
                // Shown at once, Windows filled it with a pale blue box for a frame.
                entry.unpainted = entry
                    .tabs
                    .iter()
                    .filter(|tab| {
                        old.unpainted.contains(&tab.id)
                            || !old
                                .tabs
                                .iter()
                                .any(|before| before.id == tab.id && before.offset == tab.offset)
                    })
                    .map(|tab| tab.id.clone())
                    .collect();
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
                let tabs_changed = old.map_or(true, |o| o.tabs != entry.tabs || o.side != entry.side);
                if moved || tabs_changed {
                    set_click_area(&window, entry);
                }
                if tabs_changed {
                    // Sent through the main thread's queue, after the click area above: a tab
                    // removed from the page while its part of the rail still showed (the main
                    // thread busy showing that tab's note) was a pale blue box for a frame
                    let snapshot = entry.snapshot();
                    let handle = app.clone();
                    let target = label.clone();
                    super::on_main_thread(&window, move || {
                        let _ = handle.emit_to(target.as_str(), "rail:updated", snapshot);
                    });
                }
                if !entry.unpainted.is_empty() {
                    reveal_painted_tabs_later(app, label);
                }
                // A tab that just arrived while the user is in Stash (a note docked or tucked)
                // must be in sight: the rail, which other windows may cover, comes to the
                // front once, without taking the focus. Never over another program the user
                // is in (a tab from a sync, say): that is the program's place.
                let gained_tab = super::other_program_in_front().is_none()
                    && old.map_or(false, |o| {
                        entry
                            .tabs
                            .iter()
                            .any(|tab| !o.tabs.iter().any(|before| before.id == tab.id))
                    });
                if gained_tab {
                    bring_to_front(&window);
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
    let built = super::stash_window_builder(app, label, url)
        .title("Stash")
        .inner_size(entry.phys_w as f64 / entry.scale, entry.phys_h as f64 / entry.scale)
        .position(entry.phys_x as f64 / entry.scale, entry.phys_y as f64 / entry.scale)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        // Not always on top: other windows cover its tabs like any window's
        .resizable(false)
        .focused(false)
        // Hidden until its page has painted: a fresh WebView is white for a moment, which
        // would flash a white strip down the screen edge. It is then shown without the focus
        // (`show_without_focus`), past tao, which keeps taking it for hidden: never call
        // tao's show/hide or style setters on a rail (always-on-top, resizable, focusable,
        // ignore-cursor...), they would rewrite its styles without WS_VISIBLE and it would
        // vanish. Rails are only placed, shaped and destroyed.
        .visible(false)
        .build();
    if let Ok(window) = built {
        // Physical placement is exact on mixed-DPI setups. Only its tabs draw and take
        // clicks: everywhere else along the edge, clicks reach the program underneath.
        place_rail(&window, entry);
        remove_frame(&window);
        // Shown whole the first time, its transparent page drawn over all of it, and shaped
        // to its tabs only after that: a part of the rail never once on screen showed as a
        // pale blue box the first time it was uncovered (all of it, on the first press of a
        // tab after the app started)
        if let Some(rails) = app.try_state::<RailState>() {
            rails
                .unprimed
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(label.to_string());
        }
        let handle = app.clone();
        let rail = label.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(PRIME_WAIT_MS));
            prime(&handle, &rail);
        });
        // Windows' own show animation zoomed the whole edge-long strip from the screen's
        // middle, so a first tab grew and slid sideways; tabs slide out of the edge instead
        super::set_window_transitions(&window, false);
        schedule_reveal_fallback(app, label.to_string(), false);
    }
}


/// Puts a rail on top of the other (not always-on-top) windows, without activating it.
fn bring_to_front(window: &WebviewWindow) {
    let win = window.clone();
    super::on_main_thread(window, move || {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            };
            if let Ok(hwnd) = win.hwnd() {
                // SAFETY: a live window handle; only its place in the z-order changes
                unsafe {
                    SetWindowPos(
                        hwnd.0 as _,
                        HWND_TOP,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = win;
        }
    });
}

/// Takes the window frame styles (title bar, borders, system menu) off a rail. tao keeps
/// them on a window without decorations and only hides the frame from view; but a window
/// shaped with a region, as a rail is, is drawn by Windows without its modern frame, and each
/// time a click on a tab activates it, Windows painted the old-style frame: a pale title bar
/// with its buttons along the whole rail while the whole rail takes clicks, and pale lines
/// along the tabs' edges and in their rounded corners otherwise. A raw style change, past
/// tao, like the rest of a rail's handling.
fn remove_frame(window: &WebviewWindow) {
    let win = window.clone();
    super::on_main_thread(window, move || {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CAPTION,
                WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
            };
            let Ok(hwnd) = win.hwnd() else {
                return;
            };
            let frame = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
            // SAFETY: a live window handle; only its frame styles change, and the frame is
            // then recomputed in place without moving, resizing or activating it
            unsafe {
                let style = GetWindowLongW(hwnd.0 as _, GWL_STYLE) as u32;
                if style & frame == 0 {
                    return;
                }
                SetWindowLongW(hwnd.0 as _, GWL_STYLE, (style & !frame) as i32);
                SetWindowPos(
                    hwnd.0 as _,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = win;
        }
    });
}

/// How long a new rail waits for its page to say it is on screen before it is shaped to its
/// tabs anyway.
const PRIME_WAIT_MS: u64 = 1000;

/// A new rail's page has been on screen whole: from now on it shows only its tabs.
fn prime(app: &AppHandle, label: &str) {
    let Some(rails) = app.try_state::<RailState>() else {
        return;
    };
    let was_unprimed = rails
        .unprimed
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(label);
    if !was_unprimed {
        return;
    }
    let entry = rails
        .rails
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(label)
        .cloned();
    if let (Some(entry), Some(window)) = (entry, app.get_webview_window(label)) {
        set_click_area(&window, &entry);
    }
}

/// Shapes a rail window to its click area (`RailEntry::click_area`): outside it the rail
/// neither draws nor takes the mouse, so Windows itself passes those clicks through. A new
/// rail keeps its whole shape until it is primed (see `create_rail`).
fn set_click_area(window: &WebviewWindow, entry: &RailEntry) {
    let unprimed = window.app_handle().try_state::<RailState>().is_some_and(|rails| {
        rails
            .unprimed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(window.label())
    });
    if unprimed {
        return;
    }
    let area = entry.click_area();
    let win = window.clone();
    super::on_main_thread(window, move || set_window_region(&win, area.as_deref()));
}

#[cfg(target_os = "windows")]
fn set_window_region(window: &WebviewWindow, rects: Option<&[(i32, i32, i32, i32)]>) {
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    // SAFETY: a live window handle; the region goes to Windows on success (it owns it from
    // then on) and is freed here on failure
    unsafe {
        let Some(rects) = rects else {
            SetWindowRgn(hwnd.0 as _, 0 as _, 1);
            return;
        };
        let region = CreateRectRgn(0, 0, 0, 0);
        if region as usize == 0 {
            return;
        }
        for &(left, top, right, bottom) in rects {
            let part = CreateRectRgn(left, top, right, bottom);
            if part as usize != 0 {
                CombineRgn(region, region, part, RGN_OR);
                DeleteObject(part);
            }
        }
        if SetWindowRgn(hwnd.0 as _, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn set_window_region(_window: &WebviewWindow, _rects: Option<&[(i32, i32, i32, i32)]>) {}

/// The tabs a rail window shows (it asks once on load, then listens for `rail:updated`).
pub fn rail_snapshot(app: &AppHandle, label: &str) -> Option<RailSnapshot> {
    let rails = app.try_state::<RailState>()?;
    let registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
    registry.get(label).map(RailEntry::snapshot)
}

/// While a tab is pressed or dragged its rail takes the mouse along the whole edge, so a tab
/// that starts sliding is neither cut off nor loses the pointer once it leaves its old place.
/// How long a tab waits for its page to say it is drawn before it is shown anyway (a page
/// that gets no animation frames never says so).
const PAINT_WAIT_MS: u64 = 250;

/// Shows the tabs still waiting to be drawn on rail `label` after `PAINT_WAIT_MS`, if the
/// page has not said by then that it drew them.
fn reveal_painted_tabs_later(app: &AppHandle, label: &str) {
    let handle = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(PAINT_WAIT_MS));
        reveal_tabs(&handle, &label, None);
    });
}

/// The rail page has drawn these tabs (id and offset) at their place: they join the
/// click area. A tab moved again since then waits for its next drawing.
pub fn rail_painted(app: &AppHandle, label: &str, drawn: Vec<(String, f64)>) {
    prime(app, label);
    reveal_tabs(app, label, Some(drawn.as_slice()));
}

/// Takes the drawn tabs (all of them with `None`) off rail `label`'s unpainted list and
/// reshapes its click area if any was waiting.
fn reveal_tabs(app: &AppHandle, label: &str, drawn: Option<&[(String, f64)]>) {
    let Some(rails) = app.try_state::<RailState>() else {
        return;
    };
    let entry = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let Some(entry) = registry.get_mut(label) else {
            return;
        };
        if entry.unpainted.is_empty() {
            return;
        }
        let before = entry.unpainted.len();
        let tabs = entry.tabs.clone();
        entry.unpainted.retain(|id| match drawn {
            None => false,
            Some(drawn) => !tabs.iter().any(|tab| {
                &tab.id == id
                    && drawn
                        .iter()
                        .any(|(drawn_id, offset)| drawn_id == id && *offset == tab.offset)
            }),
        });
        if entry.unpainted.len() == before {
            return;
        }
        entry.clone()
    };
    if let Some(window) = app.get_webview_window(label) {
        set_click_area(&window, &entry);
    }
}

pub fn set_rail_interacting(app: &AppHandle, label: &str, active: bool) {
    let Some(rails) = app.try_state::<RailState>() else {
        return;
    };
    let entry = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        registry.get_mut(label).map(|entry| {
            entry.interacting = active;
            entry.clone()
        })
    };
    if let (Some(entry), Some(window)) = (entry, app.get_webview_window(label)) {
        set_click_area(&window, &entry);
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
    let (side, start, clamped, entry) = {
        let mut registry = rails.rails.lock().unwrap_or_else(|p| p.into_inner());
        let entry = registry
            .get_mut(label)
            .ok_or_else(|| "Rail not found".to_string())?;
        let clamped = clamp_tab_offset(offset, entry.edge_length);
        if let Some(tab) = entry.tabs.iter_mut().find(|t| t.id == note_id) {
            tab.offset = clamped;
        }
        (entry.side, entry.edge_start, clamped, entry.clone())
    };
    // The tab takes clicks at its new place (unless it is still being dragged)
    if let Some(window) = app.get_webview_window(label) {
        set_click_area(&window, &entry);
    }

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
            unpainted: HashSet::new(),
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
            unpainted: HashSet::new(),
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
            unpainted: HashSet::new(),
        }
    }

    #[test]
    fn click_area_covers_only_the_tabs_in_physical_pixels() {
        let rail = entry(DockSide::Right, vec![100.0]);
        // Tab spans y 150..348 physical (100 * 1.5, length 132 * 1.5), the rail's full width
        assert_eq!(rail.click_area(), Some(vec![(0, 150, 45, 348)]));
        // No tabs: nothing takes clicks
        assert_eq!(entry(DockSide::Right, vec![]).click_area(), Some(vec![]));
        // A tab being dragged: the whole rail takes the mouse
        let mut dragging = entry(DockSide::Right, vec![100.0]);
        dragging.interacting = true;
        assert_eq!(dragging.click_area(), None);
        // A tab the page has not drawn yet at its place stays out until it has
        let mut arriving = entry(DockSide::Right, vec![100.0, 400.0]);
        let first = arriving.tabs[0].id.clone();
        arriving.unpainted.insert(first);
        assert_eq!(arriving.click_area(), Some(vec![(0, 600, 45, 798)]));
    }

    #[test]
    fn top_rail_tabs_run_along_x() {
        let rail = entry(DockSide::Top, vec![200.0, 500.5]);
        // Tabs span x 300..498 and 750..949 (rounded outwards), y 0..45
        assert_eq!(
            rail.click_area(),
            Some(vec![(300, 0, 498, 45), (750, 0, 949, 45)])
        );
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
}
