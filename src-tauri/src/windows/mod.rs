use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{
    AppHandle, DragDropEvent, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, Position,
    Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::models::{utc_now_iso, DockSide, NoteRecord, WindowBounds};
use crate::state::AppState;

pub const MIN_NOTE_WIDTH: f64 = 256.0;
pub const MIN_NOTE_HEIGHT: f64 = 190.0;
pub const COLLAPSED_HEIGHT: f64 = 44.0;
pub const DOCK_WIDTH: f64 = 42.0;
pub const DOCK_HEIGHT: f64 = 196.0;

#[derive(Debug, Clone, Serialize)]
pub struct DroppedFileItem {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

pub fn note_window_label(note_id: &str) -> String {
    format!("note-{note_id}")
}

pub fn apply_window_vibrancy(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        if window_vibrancy::apply_acrylic(window, Some((18, 18, 24, 140))).is_err() {
            let _ = window_vibrancy::apply_mica(window, Some(true));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub fn emit_note_updated(app: &AppHandle, note: &NoteRecord) {
    let _ = app.emit_to(note_window_label(&note.id), "note:updated", note);
    let _ = app.emit("notes:changed", ());
}

pub fn emit_note_updated_only(app: &AppHandle, note: &NoteRecord) {
    let _ = app.emit_to(note_window_label(&note.id), "note:updated", note);
}

pub fn emit_notes_changed(app: &AppHandle) {
    let _ = app.emit("notes:changed", ());
}

/// Starts a single lightweight background thread that flushes debounced Move/Resize
/// geometry updates (~300ms after the last event) without spawning per-event threads.
pub fn start_geometry_flush_loop(app: AppHandle) {
    let pending = {
        let state = app.state::<AppState>();
        state.pending_geometry.clone()
    };

    std::thread::spawn(move || {
        let (lock, cvar) = &*pending;
        loop {
            let should_flush = {
                let mut map = lock.lock().unwrap_or_else(|p| p.into_inner());
                while map.is_empty() {
                    map = cvar.wait(map).unwrap_or_else(|p| p.into_inner());
                }
                let earliest = map.values().map(|g| g.deadline).min();
                let now = std::time::Instant::now();
                match earliest {
                    Some(dl) if dl > now => {
                        let _ = cvar
                            .wait_timeout(map, dl.saturating_duration_since(now))
                            .unwrap_or_else(|p| p.into_inner());
                        false
                    }
                    _ => true,
                }
            };

            if should_flush {
                if let Some(state) = app.try_state::<AppState>() {
                    state.flush_due_window_geometry(std::time::Instant::now());
                }
            }
        }
    });
}

/// Ensures a hidden-until-painted window is revealed even if frontend bootstrap takes longer
/// or encounters an unexpected error, while respecting `hide_all_notes` cancellations.
fn schedule_reveal_fallback(app: &AppHandle, label: String, should_focus: bool) {
    let hide_gen = app
        .try_state::<AppState>()
        .map(|s| {
            let gen = s.hide_generation.load(Ordering::SeqCst);
            let mut map = s
                .window_open_generation
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            map.insert(label.clone(), gen);
            gen
        })
        .unwrap_or(0);
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1600));
        if label.starts_with("note-") {
            if let Some(state) = handle.try_state::<AppState>() {
                if state.hide_generation.load(Ordering::SeqCst) != hide_gen {
                    return;
                }
            }
        }
        if let Some(win) = handle.get_webview_window(&label) {
            if !win.is_visible().unwrap_or(true) {
                let _ = win.show();
                if should_focus {
                    let _ = win.set_focus();
                }
            }
        }
    });
}

pub fn hub_window_title(locale: &str) -> &'static str {
    if locale == "en" {
        "Stash — Notes Manager"
    } else {
        "Stash — Not Yöneticisi"
    }
}

/// Keeps the Hub's OS window title (taskbar / Alt+Tab) in the active UI language.
pub fn update_hub_title(app: &AppHandle, locale: &str) {
    if let Some(hub) = app.get_webview_window("hub") {
        let _ = hub.set_title(hub_window_title(locale));
    }
}

/// Reveals a window after React finishes painting, respecting `hide_all_notes`
/// if invoked while a note window was still bootstrapping.
pub fn reveal_window(app: &AppHandle, window: &WebviewWindow) {
    let label = window.label();
    if label.starts_with("note-") {
        if let Some(state) = app.try_state::<AppState>() {
            let current_gen = state.hide_generation.load(Ordering::SeqCst);
            let open_gen = state
                .window_open_generation
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(label)
                .copied();
            if let Some(recorded) = open_gen {
                if recorded != current_gen {
                    return;
                }
            }
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

fn monitor_logical_rect(m: &Monitor) -> (f64, f64, f64, f64) {
    let scale = m.scale_factor();
    (
        m.position().x as f64 / scale,
        m.position().y as f64 / scale,
        m.size().width as f64 / scale,
        m.size().height as f64 / scale,
    )
}

/// Multi-monitor aware clamping: preserves positions on secondary displays and
/// only pulls windows back to the primary monitor if their previous display was disconnected.
fn clamp_bounds_to_monitor(app: &AppHandle, x: f64, y: f64, width: f64, height: f64) -> (f64, f64) {
    let cx = x + width * 0.5;
    let cy = y + height * 0.5;

    let target_monitor = app
        .available_monitors()
        .ok()
        .and_then(|monitors| {
            monitors.into_iter().find(|m| {
                let (mx, my, mw, mh) = monitor_logical_rect(m);
                cx >= mx && cx <= mx + mw && cy >= my && cy <= my + mh
            })
        })
        .or_else(|| app.primary_monitor().ok().flatten());

    let Some(monitor) = target_monitor else {
        return (x.max(0.0), y.max(0.0));
    };

    let (mx, my, mw, mh) = monitor_logical_rect(&monitor);
    let max_x = (mx + mw - width.min(mw)).max(mx);
    let max_y = (my + mh - height.min(mh)).max(my);

    (x.clamp(mx, max_x), y.clamp(my, max_y))
}

pub fn open_note_window(app: &AppHandle, note: &NoteRecord) -> Result<(), String> {
    let label = note_window_label(&note.id);

    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let is_docked = note.window.dock_side.is_some();
    let is_collapsed = note.window.is_collapsed && !is_docked;

    let (width, height, min_w, min_h) = if is_docked {
        (DOCK_WIDTH, DOCK_HEIGHT, DOCK_WIDTH, 120.0)
    } else if is_collapsed {
        (
            note.window.width.max(MIN_NOTE_WIDTH),
            COLLAPSED_HEIGHT,
            MIN_NOTE_WIDTH,
            COLLAPSED_HEIGHT,
        )
    } else {
        (
            note.window.width.max(MIN_NOTE_WIDTH),
            note.window.height.max(MIN_NOTE_HEIGHT),
            MIN_NOTE_WIDTH,
            MIN_NOTE_HEIGHT,
        )
    };

    let (x, y) = clamp_bounds_to_monitor(app, note.window.x, note.window.y, width, height);

    let title = if note.title.trim().is_empty() {
        "Stash Note".to_string()
    } else {
        note.title.clone()
    };

    let url = WebviewUrl::App(format!("note.html?id={}", note.id).into());

    let window = WebviewWindowBuilder::new(app, &label, url)
        .title(title)
        .inner_size(width, height)
        .position(x, y)
        .min_inner_size(min_w, min_h)
        .decorations(false)
        .transparent(true)
        .visible(false)
        .shadow(true)
        .skip_taskbar(true)
        .always_on_top(note.window.is_pinned || is_docked)
        .resizable(!is_docked && !is_collapsed)
        .build()
        .map_err(|e| format!("Failed to create note window: {e}"))?;

    apply_window_vibrancy(&window);
    schedule_reveal_fallback(app, label.clone(), true);

    let app_handle = app.clone();
    let tracked_id = note.id.clone();
    let tracked_label = label.clone();

    window.on_window_event(move |event| match event {
        WindowEvent::Moved(pos) => {
            // Windows sends (-32000, -32000) when minimizing a window; ignore it.
            if pos.x <= -30000 || pos.y <= -30000 {
                return;
            }
            if let Some(win) = app_handle.get_webview_window(&tracked_label) {
                if win.is_minimized().unwrap_or(false) {
                    return;
                }
                let scale = win.scale_factor().unwrap_or(1.0);
                let lx = pos.x as f64 / scale;
                let ly = pos.y as f64 / scale;

                let state = app_handle.state::<AppState>();
                state.schedule_window_position(&tracked_id, lx, ly);
            }
        }
        WindowEvent::Resized(size) => {
            if size.width == 0 || size.height == 0 {
                return;
            }
            if let Some(win) = app_handle.get_webview_window(&tracked_label) {
                if win.is_minimized().unwrap_or(false) {
                    return;
                }
                let scale = win.scale_factor().unwrap_or(1.0);
                let lw = size.width as f64 / scale;
                let lh = size.height as f64 / scale;

                let state = app_handle.state::<AppState>();
                state.schedule_window_size(&tracked_id, lw, lh);
            }
        }
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            if let Some(win) = app_handle.get_webview_window(&tracked_label) {
                let items: Vec<DroppedFileItem> = paths
                    .iter()
                    .map(|p| {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| p.to_string_lossy().to_string());
                        DroppedFileItem {
                            path: p.to_string_lossy().to_string(),
                            name,
                            is_dir: p.is_dir(),
                        }
                    })
                    .collect();
                let _ = win.emit("note:files-dropped", items);
            }
        }
        WindowEvent::Destroyed => {
            // Flush any pending Move/Resize before closing or exiting so last geometry is never lost.
            let state = app_handle.state::<AppState>();
            state.flush_window_geometry(&tracked_id);
            state
                .window_open_generation
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&tracked_label);
            // Preserve `is_open = true` during app exit / OS reboot so notes reopen automatically.
            if state.is_exiting.load(Ordering::SeqCst) {
                return;
            }
            let _ = state.db.set_window_open(&tracked_id, false);
            emit_notes_changed(&app_handle);
        }
        _ => {}
    });

    Ok(())
}

pub fn restore_open_windows(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let total = state.db.count_notes()?;

    if total == 0 {
        let welcome = state.seed_welcome_note()?;
        open_note_window(app, &welcome)?;
        return Ok(());
    }

    let notes = state.db.list_notes()?;
    let open_notes: Vec<NoteRecord> = notes
        .into_iter()
        .filter(|n| n.window.is_open && !n.is_archived && n.deleted_at.is_none())
        .collect();

    for note in open_notes {
        let _ = open_note_window(app, &note);
    }

    Ok(())
}

pub fn create_and_open_note(app: &AppHandle) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    let note = state.create_note(Default::default())?;
    open_note_window(app, &note)?;
    emit_notes_changed(app);
    Ok(note)
}

pub fn set_note_pinned(app: &AppHandle, note_id: &str, pinned: bool) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    record.window.is_pinned = pinned;
    state.db.update_window_state(note_id, &record.window)?;

    if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
        let effective_top = pinned || record.window.dock_side.is_some();
        let _ = win.set_always_on_top(effective_top);
    }

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn set_note_locked(app: &AppHandle, note_id: &str, locked: bool) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    record.window.is_locked = locked;
    state.db.update_window_state(note_id, &record.window)?;

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn set_note_collapsed(
    app: &AppHandle,
    note_id: &str,
    collapsed: bool,
) -> Result<NoteRecord, String> {
    let label = note_window_label(note_id);
    let win = app.get_webview_window(&label);
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);

    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    let mut was_docked = false;
    let mut restored_pos: Option<(f64, f64)> = None;

    if record.window.dock_side.is_some() {
        was_docked = true;
        record.window.dock_side = None;
        if let Some(bounds) = record.window.pre_dock_bounds.take() {
            let (cx, cy) = clamp_bounds_to_monitor(
                app,
                bounds.x,
                bounds.y,
                bounds.width,
                if collapsed { COLLAPSED_HEIGHT } else { bounds.height },
            );
            record.window.x = cx;
            record.window.y = cy;
            record.window.width = bounds.width;
            record.window.height = bounds.height;
            restored_pos = Some((cx, cy));
        }
    }

    let (target_width, target_height) = if collapsed && !record.window.is_collapsed {
        record.window.pre_collapse_height = Some(record.window.height.max(MIN_NOTE_HEIGHT));
        record.window.is_collapsed = true;
        (record.window.width.max(MIN_NOTE_WIDTH), COLLAPSED_HEIGHT)
    } else if !collapsed && record.window.is_collapsed {
        record.window.is_collapsed = false;
        let restored_h = record
            .window
            .pre_collapse_height
            .take()
            .unwrap_or(record.window.height)
            .max(MIN_NOTE_HEIGHT);
        record.window.height = restored_h;
        (record.window.width.max(MIN_NOTE_WIDTH), restored_h)
    } else {
        let h = if record.window.is_collapsed {
            COLLAPSED_HEIGHT
        } else {
            record.window.height.max(MIN_NOTE_HEIGHT)
        };
        (record.window.width.max(MIN_NOTE_WIDTH), h)
    };

    state.db.update_window_state(note_id, &record.window)?;

    if let Some(win) = win {
        if collapsed {
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                MIN_NOTE_WIDTH,
                COLLAPSED_HEIGHT,
            ))));
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_width, target_height)));
            let _ = win.set_resizable(false);
        } else {
            let _ = win.set_resizable(true);
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                MIN_NOTE_WIDTH,
                MIN_NOTE_HEIGHT,
            ))));
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_width, target_height)));
        }
        if let Some((rx, ry)) = restored_pos {
            let _ = win.set_position(Position::Logical(LogicalPosition::new(rx, ry)));
        } else if was_docked {
            let (cx, cy) = clamp_bounds_to_monitor(
                app,
                record.window.x,
                record.window.y,
                target_width,
                target_height,
            );
            let _ = win.set_position(Position::Logical(LogicalPosition::new(cx, cy)));
        }
        let _ = win.set_always_on_top(record.window.is_pinned);
    }

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn set_note_docked(
    app: &AppHandle,
    note_id: &str,
    side: Option<DockSide>,
) -> Result<NoteRecord, String> {
    let label = note_window_label(note_id);
    let win = app.get_webview_window(&label);

    let monitor = win
        .as_ref()
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());

    let (mx, my, mw, mh) = monitor
        .as_ref()
        .map(monitor_logical_rect)
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0));

    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    let (target_x, target_y, target_w, target_h) = match side {
        Some(dock_side) => {
            if record.window.dock_side.is_none() {
                let restored_h = if record.window.is_collapsed {
                    record
                        .window
                        .pre_collapse_height
                        .unwrap_or(record.window.height)
                        .max(MIN_NOTE_HEIGHT)
                } else {
                    record.window.height.max(MIN_NOTE_HEIGHT)
                };
                record.window.pre_dock_bounds = Some(WindowBounds {
                    x: record.window.x,
                    y: record.window.y,
                    width: record.window.width.max(MIN_NOTE_WIDTH),
                    height: restored_h,
                });
            }

            let dock_x = match dock_side {
                DockSide::Left => mx,
                DockSide::Right => (mx + mw - DOCK_WIDTH).max(mx),
            };
            let dock_y = record
                .window
                .y
                .clamp(my + 48.0, (my + mh - DOCK_HEIGHT - 48.0).max(my + 48.0));

            record.window.dock_side = Some(dock_side);
            record.window.is_collapsed = false;
            record.window.x = dock_x;
            record.window.y = dock_y;

            (dock_x, dock_y, DOCK_WIDTH, DOCK_HEIGHT)
        }
        None => {
            record.window.dock_side = None;
            let bounds = record.window.pre_dock_bounds.take().unwrap_or(WindowBounds {
                x: mx + 120.0,
                y: my + 120.0,
                width: record.window.width.max(MIN_NOTE_WIDTH),
                height: record.window.height.max(MIN_NOTE_HEIGHT),
            });
            let (cx, cy) =
                clamp_bounds_to_monitor(app, bounds.x, bounds.y, bounds.width, bounds.height);
            record.window.x = cx;
            record.window.y = cy;
            record.window.width = bounds.width;
            record.window.height = bounds.height;
            (cx, cy, bounds.width, bounds.height)
        }
    };

    state.db.update_window_state(note_id, &record.window)?;

    if let Some(win) = win {
        if side.is_some() {
            let _ = win.set_resizable(false);
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(DOCK_WIDTH, 120.0))));
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_w, target_h)));
            let _ = win.set_position(Position::Logical(LogicalPosition::new(target_x, target_y)));
            let _ = win.set_always_on_top(true);
        } else {
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                MIN_NOTE_WIDTH,
                MIN_NOTE_HEIGHT,
            ))));
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_w, target_h)));
            let _ = win.set_position(Position::Logical(LogicalPosition::new(target_x, target_y)));
            let _ = win.set_resizable(true);
            let _ = win.set_always_on_top(record.window.is_pinned);
            let _ = win.set_focus();
        }
    }

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn close_note_window(app: &AppHandle, note_id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let _ = state.db.set_window_open(note_id, false);

    if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
        let _ = win.close();
    }

    emit_notes_changed(app);
    Ok(())
}

pub fn show_all_notes(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let active_notes: Vec<NoteRecord> = state
        .db
        .list_notes()?
        .into_iter()
        .filter(|n| !n.is_archived && n.deleted_at.is_none())
        .collect();

    if active_notes.is_empty() {
        let _ = create_and_open_note(app)?;
        return Ok(());
    }

    for mut note in active_notes {
        note.window.is_open = true;
        let _ = state.db.set_window_open(&note.id, true);
        let _ = open_note_window(app, &note);
    }

    emit_notes_changed(app);
    Ok(())
}

pub fn hide_all_notes(app: &AppHandle) -> Result<(), String> {
    if let Some(state) = app.try_state::<AppState>() {
        state.hide_generation.fetch_add(1, Ordering::SeqCst);
    }
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|k| k.starts_with("note-"))
        .cloned()
        .collect();

    for label in labels {
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.hide();
        }
    }
    Ok(())
}

pub fn apply_bulk_note_style(
    app: &AppHandle,
    opacity: Option<f64>,
    font_scale: Option<f64>,
) -> Result<usize, String> {
    let state = app.state::<AppState>();
    state.flush_all_window_geometry();
    let notes = state.db.list_notes()?;
    let mut updated_count = 0usize;

    for mut note in notes {
        if note.deleted_at.is_some() || note.is_archived {
            continue;
        }
        if let Some(op) = opacity {
            note.window.opacity = op.clamp(0.45, 1.0);
        }
        if let Some(fs) = font_scale {
            note.window.font_scale = fs.clamp(0.75, 1.75);
        }
        state.db.update_window_state(&note.id, &note.window)?;
        emit_note_updated_only(app, &note);
        updated_count += 1;
    }

    if updated_count > 0 {
        emit_notes_changed(app);
    }
    Ok(updated_count)
}

fn find_monitor_rect_for_note(app: &AppHandle, note: &NoteRecord, win: Option<&WebviewWindow>) -> (f64, f64, f64, f64) {
    if let Some(m) = win.and_then(|w| w.current_monitor().ok().flatten()) {
        return monitor_logical_rect(&m);
    }

    let cx = note.window.x + note.window.width.max(MIN_NOTE_WIDTH) * 0.5;
    let cy = note.window.y + note.window.height.max(MIN_NOTE_HEIGHT) * 0.5;
    if let Ok(monitors) = app.available_monitors() {
        if let Some(m) = monitors.into_iter().find(|m| {
            let (mx, my, mw, mh) = monitor_logical_rect(m);
            cx >= mx && cx <= mx + mw && cy >= my && cy <= my + mh
        }) {
            return monitor_logical_rect(&m);
        }
    }

    app.primary_monitor()
        .ok()
        .flatten()
        .as_ref()
        .map(monitor_logical_rect)
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0))
}

pub fn dock_all_open_notes(app: &AppHandle, side: Option<DockSide>) -> Result<usize, String> {
    let state = app.state::<AppState>();
    state.flush_all_window_geometry();
    let notes: Vec<NoteRecord> = state
        .db
        .list_notes()?
        .into_iter()
        .filter(|n| n.deleted_at.is_none() && !n.is_archived && n.window.is_open)
        .collect();

    // Group open notes by their own monitor so secondary-display notes stay on their monitor
    let mut groups: std::collections::BTreeMap<(i64, i64, i64, i64), Vec<NoteRecord>> =
        std::collections::BTreeMap::new();
    for record in notes {
        let label = note_window_label(&record.id);
        let win = app.get_webview_window(&label);
        let (mx, my, mw, mh) = find_monitor_rect_for_note(app, &record, win.as_ref());
        let key = (mx.round() as i64, my.round() as i64, mw.round() as i64, mh.round() as i64);
        groups.entry(key).or_default().push(record);
    }

    let mut count = 0usize;
    for ((mx_i, my_i, mw_i, mh_i), group) in groups {
        let (mx, my, mw, mh) = (mx_i as f64, my_i as f64, mw_i as f64, mh_i as f64);
        let total_in_group = group.len();
        let min_y = my + 48.0;
        let max_y = (my + mh - DOCK_HEIGHT - 48.0).max(min_y);
        let step = if total_in_group > 1 {
            let natural = ((max_y - min_y) / (total_in_group - 1) as f64).min(DOCK_HEIGHT + 10.0);
            natural.max(36.0)
        } else {
            DOCK_HEIGHT + 10.0
        };

        for (idx, mut record) in group.into_iter().enumerate() {
            let label = note_window_label(&record.id);
            let win = app.get_webview_window(&label);

            let (target_x, target_y, target_w, target_h) = match side {
                Some(dock_side) => {
                    if record.window.dock_side.is_none() {
                        let restored_h = if record.window.is_collapsed {
                            record
                                .window
                                .pre_collapse_height
                                .unwrap_or(record.window.height)
                                .max(MIN_NOTE_HEIGHT)
                        } else {
                            record.window.height.max(MIN_NOTE_HEIGHT)
                        };
                        record.window.pre_dock_bounds = Some(WindowBounds {
                            x: record.window.x,
                            y: record.window.y,
                            width: record.window.width.max(MIN_NOTE_WIDTH),
                            height: restored_h,
                        });
                    }

                    let dock_x = match dock_side {
                        DockSide::Left => mx,
                        DockSide::Right => (mx + mw - DOCK_WIDTH).max(mx),
                    };
                    let dock_y = (min_y + (idx as f64) * step).clamp(min_y, max_y);

                    record.window.dock_side = Some(dock_side);
                    record.window.is_collapsed = false;
                    record.window.x = dock_x;
                    record.window.y = dock_y;

                    (dock_x, dock_y, DOCK_WIDTH, DOCK_HEIGHT)
                }
                None => {
                    if record.window.dock_side.is_none() {
                        continue;
                    }
                    record.window.dock_side = None;
                    let bounds = record.window.pre_dock_bounds.take().unwrap_or(WindowBounds {
                        x: mx + 120.0 + (idx as f64) * 32.0,
                        y: my + 100.0 + (idx as f64) * 32.0,
                        width: record.window.width.max(MIN_NOTE_WIDTH),
                        height: record.window.height.max(MIN_NOTE_HEIGHT),
                    });
                    let (cx, cy) =
                        clamp_bounds_to_monitor(app, bounds.x, bounds.y, bounds.width, bounds.height);
                    record.window.x = cx;
                    record.window.y = cy;
                    record.window.width = bounds.width;
                    record.window.height = bounds.height;
                    (cx, cy, bounds.width, bounds.height)
                }
            };

            state.db.update_window_state(&record.id, &record.window)?;

            if let Some(win) = win {
                if side.is_some() {
                    let _ = win.set_resizable(false);
                    let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(DOCK_WIDTH, 120.0))));
                    let _ = win.set_size(Size::Logical(LogicalSize::new(target_w, target_h)));
                    let _ = win.set_position(Position::Logical(LogicalPosition::new(
                        target_x, target_y,
                    )));
                    let _ = win.set_always_on_top(true);
                } else {
                    let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                        MIN_NOTE_WIDTH,
                        MIN_NOTE_HEIGHT,
                    ))));
                    let _ = win.set_size(Size::Logical(LogicalSize::new(target_w, target_h)));
                    let _ = win.set_position(Position::Logical(LogicalPosition::new(
                        target_x, target_y,
                    )));
                    let _ = win.set_resizable(true);
                    let _ = win.set_always_on_top(record.window.is_pinned);
                }
            }

            emit_note_updated_only(app, &record);
            count += 1;
        }
    }

    if count > 0 {
        emit_notes_changed(app);
    }
    Ok(count)
}

pub fn open_hub_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("hub") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let locale = app
        .try_state::<AppState>()
        .map(|state| state.db.get_app_locale())
        .unwrap_or_else(|| "tr".to_string());
    let hub_title = hub_window_title(&locale);
    let window = WebviewWindowBuilder::new(app, "hub", WebviewUrl::App("hub.html".into()))
        .title(hub_title)
        .inner_size(900.0, 620.0)
        .min_inner_size(680.0, 440.0)
        .center()
        .decorations(false)
        .transparent(true)
        .visible(false)
        .shadow(true)
        .resizable(true)
        .build()
        .map_err(|e| format!("Failed to open Hub window: {e}"))?;

    apply_window_vibrancy(&window);
    schedule_reveal_fallback(app, "hub".to_string(), true);
    Ok(())
}

pub fn archive_note(app: &AppHandle, note_id: &str, archived: bool) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    record.is_archived = archived;
    record.updated_at = utc_now_iso();
    if archived {
        record.window.is_open = false;
    }
    state.db.upsert_note(&record)?;

    if archived {
        if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
            let _ = win.close();
        }
    }

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn trash_note(app: &AppHandle, note_id: &str) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    let now = utc_now_iso();
    record.deleted_at = Some(now.clone());
    record.updated_at = now;
    record.window.is_open = false;
    state.db.upsert_note(&record)?;

    if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
        let _ = win.close();
    }

    emit_note_updated(app, &record);
    Ok(record)
}
