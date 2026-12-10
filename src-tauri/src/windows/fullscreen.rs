//! Pinned notes step back while a fullscreen program (a game, a video, a slideshow) is in
//! front of their screen: an always-on-top window over it shows over the picture, and over a
//! fullscreen game it keeps Windows from handing the game the screen directly, which costs
//! the game frames and adds lag. They are put back on top once that program is no longer in
//! front. A note opened beside its edge needs none of this: unless the user pinned it, it
//! steps behind any other program as soon as that program takes the focus.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::state::AppState;

/// How often the program in front is checked, while any note window is open.
const CHECK: Duration = Duration::from_secs(1);

/// A fullscreen program in front: its window and its monitor (physical px: left, top,
/// right, bottom).
#[derive(Clone, Copy, PartialEq)]
struct Fullscreen {
    window: usize,
    monitor: (i32, i32, i32, i32),
}

/// Pinned note windows sent behind a fullscreen program, by label, with that program's window.
fn stepped_back() -> &'static Mutex<HashMap<String, usize>> {
    static STEPPED_BACK: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    STEPPED_BACK.get_or_init(Default::default)
}

/// Starts the check. It reads only the window in front (a few cheap Win32 calls) and, while
/// a fullscreen program is in front, which notes are pinned, all off the main thread. The
/// main thread gets work only when one of these changes.
pub fn start_fullscreen_watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last: (Option<Fullscreen>, BTreeSet<String>) = (None, BTreeSet::new());
        loop {
            std::thread::sleep(CHECK);
            let labels: Vec<String> = app
                .webview_windows()
                .into_keys()
                .filter(|label| label.starts_with("note-"))
                .collect();
            let now = if labels.is_empty() { None } else { fullscreen_in_front() };
            if now.is_none() && last.0.is_none() {
                continue;
            }
            let current = (now, pinned_free_notes(&app, &labels));
            if current == last {
                continue;
            }
            last = current.clone();
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || apply(&handle, current.0, &current.1));
        }
    });
}

/// The labels of the note windows whose note is pinned and not at a screen edge.
fn pinned_free_notes(app: &AppHandle, labels: &[String]) -> BTreeSet<String> {
    let Some(state) = app.try_state::<AppState>() else {
        return BTreeSet::new();
    };
    labels
        .iter()
        .filter(|label| {
            label.strip_prefix("note-").is_some_and(|id| {
                state
                    .db
                    .get_note(id)
                    .ok()
                    .flatten()
                    .is_some_and(|note| note.window.is_pinned && note.window.dock_side.is_none())
            })
        })
        .cloned()
        .collect()
}

/// Sends the pinned notes on the fullscreen program's screen behind it, and puts every
/// note sent back earlier on top again once it is no longer needed. Runs on the main thread.
fn apply(app: &AppHandle, fullscreen: Option<Fullscreen>, pinned: &BTreeSet<String>) {
    let windows = app.webview_windows();
    let mut stepped = stepped_back().lock().unwrap_or_else(|p| p.into_inner());
    // Closed windows are forgotten
    stepped.retain(|label, _| windows.contains_key(label));
    for (label, window) in windows {
        if !label.starts_with("note-") {
            continue;
        }
        let is_pinned = pinned.contains(&label);
        let behind = fullscreen.filter(|f| is_pinned && is_on(&window, f.monitor));
        match behind {
            Some(f) => {
                if stepped.get(&label) != Some(&f.window) {
                    super::step_behind(&window, f.window);
                    stepped.insert(label, f.window);
                }
            }
            None => {
                if stepped.remove(&label).is_some() && is_pinned {
                    let _ = window.set_always_on_top(true);
                }
            }
        }
    }
}

/// Whether the window's centre lies on `monitor` (physical px).
fn is_on(window: &WebviewWindow, monitor: (i32, i32, i32, i32)) -> bool {
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return false;
    };
    let cx = pos.x + size.width as i32 / 2;
    let cy = pos.y + size.height as i32 / 2;
    cx >= monitor.0 && cx < monitor.2 && cy >= monitor.1 && cy < monitor.3
}

/// Whether a window (left, top, right, bottom) covers all of `monitor`.
fn covers(window: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) -> bool {
    window.0 <= monitor.0 && window.1 <= monitor.1 && window.2 >= monitor.2 && window.3 >= monitor.3
}

/// The program in front, if it runs fullscreen: its window covers its whole monitor, has no
/// title bar and is not maximized (with the taskbar set to hide itself, a maximized window
/// covers the monitor too, and frameless programs have no title bar). Stash's own windows and
/// the desktop do not count.
#[cfg(target_os = "windows")]
fn fullscreen_in_front() -> Option<Fullscreen> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
        GetWindowThreadProcessId, IsZoomed, GWL_STYLE, WS_CAPTION,
    };
    // SAFETY: reads of another window's state; every handle is checked before use and the
    // out-parameters are plain structs sized as Windows expects
    unsafe {
        let front = GetForegroundWindow();
        if front as usize == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, &mut pid);
        if pid == GetCurrentProcessId() {
            return None;
        }
        let mut class = [0u16; 16];
        let len = GetClassNameW(front, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if class == "Progman" || class == "WorkerW" {
            return None;
        }
        if (GetWindowLongW(front, GWL_STYLE) as u32) & WS_CAPTION == WS_CAPTION
            || IsZoomed(front) != 0
        {
            return None;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(front, &mut rect) == 0 {
            return None;
        }
        let monitor = MonitorFromWindow(front, MONITOR_DEFAULTTONULL);
        if monitor as usize == 0 {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let m = info.rcMonitor;
        let monitor = (m.left, m.top, m.right, m.bottom);
        covers((rect.left, rect.top, rect.right, rect.bottom), monitor).then_some(Fullscreen {
            window: front as usize,
            monitor,
        })
    }
}

#[cfg(not(target_os = "windows"))]
fn fullscreen_in_front() -> Option<Fullscreen> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_covering_its_whole_monitor_counts_as_fullscreen() {
        assert!(covers((0, 0, 1920, 1080), (0, 0, 1920, 1080)));
        // Reaching past the edges, as some games' windows do
        assert!(covers((-8, -8, 1928, 1088), (0, 0, 1920, 1080)));
        // Leaving the taskbar's strip free
        assert!(!covers((0, 0, 1920, 1040), (0, 0, 1920, 1080)));
        // On another monitor
        assert!(!covers((1920, 0, 3840, 1080), (0, 0, 1920, 1080)));
    }
}
