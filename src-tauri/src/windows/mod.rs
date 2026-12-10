pub mod fullscreen;
pub mod rail;

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{
    AppHandle, DragDropEvent, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, Position,
    Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::models::{DockSide, NoteRecord, NoteWindowState, WindowBounds};
use crate::state::AppState;

pub const MIN_NOTE_WIDTH: f64 = 256.0;
pub const MIN_NOTE_HEIGHT: f64 = 190.0;
/// Collapsed notes shrink to a compact title pill; their expanded width is kept in the DB.
pub const COLLAPSED_HEIGHT: f64 = 40.0;
pub const COLLAPSED_WIDTH: f64 = 204.0;
/// Edge tabs: a slim strip in the note's color, as wide as the open note's edge spine.
pub const DOCK_WIDTH: f64 = 30.0;
pub const DOCK_HEIGHT: f64 = 132.0;

#[derive(Debug, Clone, Serialize)]
pub struct DroppedFileItem {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

pub fn note_window_label(note_id: &str) -> String {
    format!("note-{note_id}")
}

/// Windows 11 22H2: from this build on acrylic is drawn by Windows' own system backdrop.
#[cfg(target_os = "windows")]
const SYSTEM_BACKDROP_BUILD: u32 = 22621;

/// Whether this Windows draws acrylic the old, laggy way (before 11 22H2). An unknown build
/// counts as a new one: blur lags there, as acrylic does on the old ones.
#[cfg(target_os = "windows")]
fn has_old_acrylic() -> bool {
    windows_build().is_some_and(|build| build < SYSTEM_BACKDROP_BUILD)
}

/// The running Windows build number, if it can be read.
#[cfg(target_os = "windows")]
fn windows_build() -> Option<u32> {
    static BUILD: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
        use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
        // SAFETY: a zeroed struct with its size set, as RtlGetVersion expects
        unsafe {
            let mut info: OSVERSIONINFOW = std::mem::zeroed();
            info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
            (RtlGetVersion(&mut info) == 0 && info.dwBuildNumber != 0).then_some(info.dwBuildNumber)
        }
    })
}

pub fn apply_window_vibrancy(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        // Before Windows 11 22H2 acrylic is drawn the old way, which makes the window lag
        // while it is dragged or resized (and with it the screen around it): there the
        // glass is a plain blur, which those versions draw smoothly
        if has_old_acrylic() {
            let _ = window_vibrancy::apply_blur(window, Some((18, 18, 24, 140)));
        } else if window_vibrancy::apply_acrylic(window, Some((18, 18, 24, 140))).is_err() {
            let _ = window_vibrancy::apply_mica(window, Some(true));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// The glass (acrylic) and system shadow behind a note window. Off for a note at a screen
/// edge: wherever its page is transparent (around the header chips, or the whole window
/// while it slides in or out) the glass showed as a grey box, and acrylic is costly anyway.
pub fn set_window_glass(window: &WebviewWindow, enabled: bool) {
    set_window_backdrop(window, enabled, enabled);
}

/// Whether Windows plays its own animation (a short fade and zoom) when the window is shown
/// or hidden. On for a free note: it fades the glass, shadow, rounded corners and note
/// together, where any motion of the note inside its window left them behind (an empty
/// shadow outline, a grey box, pale corner dots). Off where the page plays its own motion
/// in a window without glass or shadow (a note beside its edge sliding out of its tab, the
/// edge rails): both at once zoomed and shifted the sliding note or tab.
pub fn set_window_transitions(window: &WebviewWindow, enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED,
        };
        if let Ok(hwnd) = window.hwnd() {
            let disabled: i32 = (!enabled).into();
            // SAFETY: a live window handle, and a BOOL the size we pass
            let _ = unsafe {
                DwmSetWindowAttribute(
                    hwnd.0 as _,
                    DWMWA_TRANSITIONS_FORCEDISABLED as _,
                    (&disabled as *const i32).cast(),
                    std::mem::size_of::<i32>() as u32,
                )
            };
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, enabled);
    }
}

/// A window taken off the screen with `cloak_window`: since when (a late fallback must not
/// uncover a window cloaked again just now), and whether it had the focus then.
#[derive(Clone, Copy)]
struct Cloak {
    since: std::time::Instant,
    was_focused: bool,
}

/// Windows taken off the screen with `cloak_window` and not yet put back, by label.
type CloakedWindows = std::sync::Mutex<std::collections::HashMap<String, Cloak>>;

fn cloaked_labels() -> &'static CloakedWindows {
    static CLOAKED: std::sync::OnceLock<CloakedWindows> = std::sync::OnceLock::new();
    CLOAKED.get_or_init(Default::default)
}

fn set_dwm_cloak(window: &WebviewWindow, cloaked: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
        if let Ok(hwnd) = window.hwnd() {
            let value: i32 = cloaked.into();
            // SAFETY: a live window handle, and a BOOL the size we pass
            let result = unsafe {
                DwmSetWindowAttribute(
                    hwnd.0 as _,
                    DWMWA_CLOAK as _,
                    (&value as *const i32).cast(),
                    std::mem::size_of::<i32>() as u32,
                )
            };
            if result != 0 {
                eprintln!("DWM cloak ({cloaked}) refused for {}: {result:#x}", window.label());
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, cloaked);
    }
}

/// Takes a window off the screen at once while it changes shape, without hiding it.
///
/// A hidden window's WebView draws nothing (Chromium stops making frames for a hidden
/// window), so a window hidden, resized and shown again came back with its old picture
/// (the pill in a note-sized window, or an empty glass box) and only then redrew: the
/// "closes twice" flicker. A cloaked window is still visible as far as Windows and the
/// WebView are concerned, so its page draws the new shape, and `uncloak_window` puts it
/// back on screen exactly as drawn.
///
/// The DWM calls run on the main thread (the window's own), queued ahead of whatever the
/// caller does to the window next, so the window is off the screen before it is resized.
/// Windows' own show/hide fade is off while it is cloaked (a cloaked window that is only
/// changing shape must never fade), and comes back with `uncloak_window`.
pub fn cloak_window(window: &WebviewWindow) {
    let cloak = Cloak {
        since: std::time::Instant::now(),
        // A hidden window reshaped and shown at once is being opened by the user (detached
        // from its tab): it gets the focus like any window opened
        was_focused: window.is_focused().unwrap_or(false) || !window.is_visible().unwrap_or(true),
    };
    cloaked_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(window.label().to_string(), cloak);
    let win = window.clone();
    on_main_thread(window, move || {
        set_window_transitions(&win, false);
        set_dwm_cloak(&win, true);
    });
}

/// Puts a window taken off the screen by `cloak_window` back, with Windows' fade for its
/// later showing and hiding (only free notes are cloaked). `Some(had the focus when it was
/// cloaked)` if it was cloaked.
pub fn uncloak_window(window: &WebviewWindow) -> Option<bool> {
    let cloak = cloaked_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(window.label());
    if cloak.is_some() {
        let win = window.clone();
        on_main_thread(window, move || {
            set_dwm_cloak(&win, false);
            set_window_transitions(&win, true);
        });
    }
    cloak.map(|cloak| cloak.was_focused)
}

/// How long after a reminder its note still comes up without the focus: past this (its
/// window was tucked, hidden by "hide all" or failed to open) the note is opened by the
/// user, and takes the focus like any window they open.
const QUIET_SHOW_MS: u64 = 8000;

type QuietWindows = std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>;

/// Note windows to show without taking the focus when they next appear (soon): brought up
/// by a reminder, not by the user, who may be typing in another program meanwhile.
fn quiet_labels() -> &'static QuietWindows {
    static QUIET: std::sync::OnceLock<QuietWindows> = std::sync::OnceLock::new();
    QUIET.get_or_init(Default::default)
}

/// The window `label` is shown without the focus if it appears within `QUIET_SHOW_MS`.
pub fn show_next_quietly(label: &str) {
    quiet_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(label.to_string(), std::time::Instant::now());
}

/// Whether the window `label` was to appear without the focus just now (and forgets it).
fn take_quiet(label: &str) -> bool {
    quiet_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(label)
        .is_some_and(|since| since.elapsed() < std::time::Duration::from_millis(QUIET_SHOW_MS))
}

/// Brings a note window to the front without the focus (a reminder came due). Focusing it
/// would take the keyboard from the program the user is typing in, and when Windows refuses
/// a background program the focus, tao forces it with a simulated Alt key press, which
/// reaches that program (its menu opens, the next keys become menu commands). A window put
/// on top of the others and back to its own band does not take the focus.
pub fn raise_without_focus(window: &WebviewWindow) {
    if !window.is_visible().unwrap_or(true) {
        // tao shows a hidden window activated. Behind another program Windows keeps the
        // keyboard where it is, but with a Stash window in front (the user in the Hub or
        // another note) the new note took it: it goes straight back. That window is in
        // front, so it gets it back directly, without tao's simulated Alt press.
        let in_front = window
            .app_handle()
            .webview_windows()
            .into_values()
            .find(|other| {
                other.label() != window.label()
                    // A rail has the focus only for a moment, after a click on its tab
                    && !other.label().starts_with(rail::RAIL_LABEL_PREFIX)
                    && other.is_focused().unwrap_or(false)
            });
        let _ = window.show();
        if let Some(other) = in_front {
            focus_window(&other);
        }
    }
    // A note beside its edge is on top of everything only while the user is in it: brought
    // up without the focus, it comes to the front once as an ordinary window, which the
    // program the user goes on with covers again (it never had the focus, so it would never
    // step back on its own). It goes on top again once the user clicks it.
    let edge_note = is_unpinned_edge_note(window);
    if edge_note {
        let _ = window.set_always_on_top(false);
        set_behind(window, true);
    }
    let keep_on_top = !edge_note && window.is_always_on_top().unwrap_or(false);
    let win = window.clone();
    on_main_thread(window, move || set_z_to_top_without_focus(&win, keep_on_top));
}

/// Whether `window` is a note opened out beside its edge that the user did not pin: on top
/// of other programs only while the user is in it.
fn is_unpinned_edge_note(window: &WebviewWindow) -> bool {
    let Some(id) = window.label().strip_prefix("note-") else {
        return false;
    };
    let Some(state) = window.app_handle().try_state::<AppState>() else {
        return false;
    };
    state.is_dock_open(id)
        && !state
            .db
            .get_note(id)
            .ok()
            .flatten()
            .is_some_and(|note| note.window.is_pinned)
}

/// Notes opened beside their edge that are not on top right now (the user moved on to another
/// program): their tab shows on the rail again, so the note can be brought back even when
/// that program covers it. By window label.
fn behind_labels() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static BEHIND: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    BEHIND.get_or_init(Default::default)
}

/// Marks a note beside its edge as behind other programs (or back on top), and lets the rail
/// show or hide its tab accordingly.
fn set_behind(window: &WebviewWindow, behind: bool) {
    let label = window.label().to_string();
    let changed = {
        let mut set = behind_labels().lock().unwrap_or_else(|p| p.into_inner());
        if behind {
            set.insert(label)
        } else {
            set.remove(&label)
        }
    };
    if changed {
        rail::request_sync(window.app_handle());
    }
}

/// Whether the note window `label` beside its edge is behind other programs right now.
pub fn is_behind(label: &str) -> bool {
    behind_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .contains(label)
}

/// Sends an always-on-top window behind the window `front` of another program: no longer
/// on top of everything, and right below that program, without activating anything. The
/// window keeps showing wherever that program does not cover it. Both steps go through the
/// main thread's queue, in this order, so the second one always comes last.
pub fn step_behind(window: &WebviewWindow, front: usize) {
    let _ = window.set_always_on_top(false);
    let win = window.clone();
    on_main_thread(window, move || place_behind(&win, front));
}

/// Puts `window` right behind the window `front`, without activating anything. Not behind a
/// window that is itself always on top (the taskbar, the Start menu, some fullscreen games):
/// Windows would make `window` always on top as well. Left at the top of the ordinary
/// windows instead, it goes under whichever window the user activates next.
fn place_behind(window: &WebviewWindow, front: usize) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetWindowPos, GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            WS_EX_TOPMOST,
        };
        // SAFETY: a read of another window's style; a handle gone by now reads as 0
        let front_on_top =
            unsafe { (GetWindowLongW(front as _, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0 };
        if front_on_top {
            return;
        }
        if let Ok(hwnd) = window.hwnd() {
            // SAFETY: a live window handle; `front` was the window in front a moment ago,
            // and a handle that is gone by now makes the call fail harmlessly
            unsafe {
                SetWindowPos(
                    hwnd.0 as _,
                    front as _,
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
        let _ = (window, front);
    }
}

/// Shows a window without activating it (an edge rail): `show()` activates the window it
/// shows, which took the focus from whatever the user was typing in. Rails are never hidden
/// again (they are destroyed), so tao not knowing it is shown does no harm.
pub fn show_without_focus(window: &WebviewWindow) {
    let win = window.clone();
    on_main_thread(window, move || {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
            if let Ok(hwnd) = win.hwnd() {
                // SAFETY: a live window handle
                unsafe {
                    ShowWindow(hwnd.0 as _, SW_SHOWNOACTIVATE);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = win.show();
        }
    });
}

/// How long after a note beside its edge lost the focus it steps behind the program in front,
/// if another program is in front by then (a quick Alt+Tab there and back changes nothing).
const STEP_BEHIND_AFTER_MS: u64 = 250;

/// The window in front, if it belongs to another program (not to Stash, and not nothing).
pub fn other_program_in_front() -> Option<usize> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };
        // SAFETY: reads of the foreground window's owner; the handle is checked first
        unsafe {
            let front = GetForegroundWindow();
            if front as usize == 0 {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(front, &mut pid);
            (pid != 0 && pid != GetCurrentProcessId()).then_some(front as usize)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Brings a window to the front with the keyboard, if Windows allows it. Used instead of
/// tao's `set_focus`, which, when Windows refuses (another program is in front and the user
/// did not just act in Stash), presses and releases a simulated Alt key into that program to
/// force it, opening its menu or key tips. Refused here, the window simply stays where it is
/// (Windows flashes it in the taskbar if it has a button).
pub fn focus_window(window: &WebviewWindow) {
    let win = window.clone();
    on_main_thread(window, move || {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetForegroundWindow, SetForegroundWindow,
            };
            if let Ok(hwnd) = win.hwnd() {
                // SAFETY: a live window handle
                unsafe {
                    if GetForegroundWindow() as usize != hwnd.0 as usize {
                        SetForegroundWindow(hwnd.0 as _);
                    }
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = win.set_focus();
        }
    });
}

fn set_z_to_top_without_focus(window: &WebviewWindow, keep_on_top: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        };
        if let Ok(hwnd) = window.hwnd() {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            // SAFETY: a live window handle; only its place in the z-order changes
            unsafe {
                SetWindowPos(hwnd.0 as _, HWND_TOPMOST, 0, 0, 0, 0, flags);
                if !keep_on_top {
                    SetWindowPos(hwnd.0 as _, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, keep_on_top);
    }
}

/// Runs `task` on the main thread: at once when called there, otherwise queued behind the
/// window work already sent there (in order with it). Run here if the queue is gone.
fn on_main_thread(window: &WebviewWindow, task: impl FnOnce() + Send + 'static) {
    let task = std::sync::Arc::new(std::sync::Mutex::new(Some(task)));
    let queued = std::sync::Arc::clone(&task);
    let sent = window.app_handle().run_on_main_thread(move || {
        if let Some(task) = queued.lock().unwrap_or_else(|p| p.into_inner()).take() {
            task();
        }
    });
    if sent.is_err() {
        if let Some(task) = task.lock().unwrap_or_else(|p| p.into_inner()).take() {
            task();
        }
    }
}

/// Whether a window is off the screen through `cloak_window` (it still reports visible).
pub fn is_cloaked(window: &WebviewWindow) -> bool {
    cloaked_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .contains_key(window.label())
}

/// Forgets a destroyed window's cloak: a new window with the same label (the note opened
/// again) is not cloaked.
pub fn forget_cloak(label: &str) {
    cloaked_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(label);
}

/// How long a window has been off the screen through `cloak_window`, if it is.
fn cloaked_for(window: &WebviewWindow) -> Option<std::time::Duration> {
    cloaked_labels()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(window.label())
        .map(|cloak| cloak.since.elapsed())
}

/// Hides a window, and if it was cloaked puts it back in the ordinary hidden state (a
/// window left both hidden and cloaked would stay invisible when shown again later).
pub fn hide_window(window: &WebviewWindow) {
    let _ = window.hide();
    // Uncloaked through the main thread's queue, so after the hide: uncloaked first, the
    // window would show its old picture for a moment
    uncloak_window(window);
}

/// The glass (acrylic) and the system shadow behind a window, each on or off. Without the
/// shadow the window also loses the outline Windows 11 draws around it (see
/// `set_window_outline`).
pub fn set_window_backdrop(window: &WebviewWindow, glass: bool, shadow: bool) {
    let _ = window.set_shadow(shadow);
    set_window_outline(window, shadow);
    if glass {
        apply_window_vibrancy(window);
        return;
    }
    #[cfg(target_os = "windows")]
    {
        if has_old_acrylic() {
            let _ = window_vibrancy::clear_blur(window);
        } else {
            let _ = window_vibrancy::clear_acrylic(window);
            let _ = window_vibrancy::clear_mica(window);
        }
    }
}

/// Whether Windows 11 rounds the window's corners and draws its thin outline (lighter while the
/// window is active). Kept for a free note, whose page is rounded as Windows rounds it.
/// Taken away beside an edge: that page is rounded more, and only on the side away from the
/// edge, so the outline showed as pale lines along the note and a pale arc in each corner,
/// brightest on a click. Ignored before Windows 11.
pub fn set_window_outline(window: &WebviewWindow, visible: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        // DWMWA_WINDOW_CORNER_PREFERENCE and DWMWA_BORDER_COLOR, with their values: the
        // default corners and outline, or square corners (DWMWCP_DONOTROUND) and no outline
        // (DWMWA_COLOR_NONE)
        const CORNER_PREFERENCE: u32 = 33;
        const BORDER_COLOR: u32 = 34;
        let (corners, border): (i32, u32) = if visible {
            (0, 0xFFFF_FFFF)
        } else {
            (1, 0xFFFF_FFFE)
        };
        if let Ok(hwnd) = window.hwnd() {
            // SAFETY: a live window handle, and values the size we pass
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd.0 as _,
                    CORNER_PREFERENCE as _,
                    (&corners as *const i32).cast(),
                    std::mem::size_of::<i32>() as u32,
                );
                let _ = DwmSetWindowAttribute(
                    hwnd.0 as _,
                    BORDER_COLOR as _,
                    (&border as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, visible);
    }
}

/// Whether a note window may have glass: not at a screen edge (see above), and not as a
/// collapsed pill, whose corners showed the glass as pale edges.
pub fn window_wants_glass(window: &NoteWindowState) -> bool {
    window.dock_side.is_none() && !window.is_collapsed
}

/// Whether a note window has the system shadow: every free note, its pill included.
pub fn window_wants_shadow(window: &NoteWindowState) -> bool {
    window.dock_side.is_none()
}

/// Turns a note window's glass and shadow on as far as its note may have them (see
/// `window_wants_glass`), or off; with `keep_shadow` only the glass goes (turning the
/// shadow off and on shifts the window's content by a pixel for a moment). A note that cannot
/// be read gets no glass, so a pill never gets its pale corners back.
pub fn set_note_window_glass(
    app: &AppHandle,
    window: &WebviewWindow,
    enabled: bool,
    keep_shadow: bool,
) {
    let Some(id) = window.label().strip_prefix("note-") else {
        set_window_backdrop(window, enabled, enabled || keep_shadow);
        return;
    };
    let note = app
        .try_state::<AppState>()
        .and_then(|state| state.db.get_note(id).ok().flatten());
    let (glass, shadow) = match note {
        Some(note) => (window_wants_glass(&note.window), window_wants_shadow(&note.window)),
        None => (false, true),
    };
    set_window_backdrop(window, enabled && glass, (enabled || keep_shadow) && shadow);
}

/// Where every window's WebView keeps its browser data: `%LOCALAPPDATA%\Stash`, under the
/// app's name instead of its bundle identifier (Tauri's default folder).
pub fn webview_data_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().local_data_dir().ok().map(|base| base.join("Stash"))
}

/// Starts a window builder that keeps its WebView data in `webview_data_dir`. Every window
/// must use the same folder: WebView2 runs one browser per folder.
pub fn stash_window_builder<'a>(
    app: &'a AppHandle,
    label: &str,
    url: WebviewUrl,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let builder = WebviewWindowBuilder::new(app, label, url);
    match webview_data_dir(app) {
        Some(dir) => builder.data_directory(dir),
        None => builder,
    }
}

/// Removes the WebView data Tauri kept under the bundle identifier
/// (`%LOCALAPPDATA%\com.stash.stickynotes`) before `webview_data_dir` took over. Only a
/// folder holding nothing but that WebView data is removed.
pub fn remove_legacy_webview_dir(app: &AppHandle) {
    let (Ok(legacy), Some(current)) = (app.path().app_local_data_dir(), webview_data_dir(app))
    else {
        return;
    };
    if legacy == current {
        return;
    }
    std::thread::spawn(move || {
        let Ok(entries) = std::fs::read_dir(&legacy) else {
            return;
        };
        let only_webview_data = entries
            .filter_map(Result::ok)
            .all(|entry| entry.file_name() == "EBWebView");
        if only_webview_data {
            let _ = std::fs::remove_dir_all(&legacy);
        }
    });
}

// Every note change also refreshes the edge rails (titles, colors, which tabs exist)
pub fn emit_note_updated(app: &AppHandle, note: &NoteRecord) {
    let _ = app.emit_to(note_window_label(&note.id), "note:updated", note);
    let _ = app.emit("notes:changed", ());
    rail::request_sync(app);
    crate::sync::notes_changed(app);
    crate::reminders::notes_changed();
}

pub fn emit_note_updated_only(app: &AppHandle, note: &NoteRecord) {
    let _ = app.emit_to(note_window_label(&note.id), "note:updated", note);
    rail::request_sync(app);
    crate::sync::notes_changed(app);
    crate::reminders::notes_changed();
}

pub fn emit_notes_changed(app: &AppHandle) {
    let _ = app.emit("notes:changed", ());
    rail::request_sync(app);
    crate::sync::notes_changed(app);
    crate::reminders::notes_changed();
}

/// How long a hidden note window lingers before it is closed, so the note can save
/// whatever was typed in its last moments (its save debounce is 240 ms).
const PARK_DELAY_MS: u64 = 600;

/// Closes a note's window without closing the note: it stays `is_open` and comes back with
/// "show all", as an edge tab, or at the next start.
pub fn park_note_window(app: &AppHandle, note_id: &str) {
    let Some(win) = app.get_webview_window(&note_window_label(note_id)) else {
        return;
    };
    app.state::<AppState>().flush_window_geometry(note_id);
    if let Some(rails) = app.try_state::<rail::RailState>() {
        rails.park(note_id);
    }
    if win.close().is_err() {
        if let Some(rails) = app.try_state::<rail::RailState>() {
            rails.take_parked(note_id);
        }
    }
}

/// Hides a note window at once and frees it shortly after, once the note has saved.
/// Opening or detaching the note in the meantime (`cancel_park`) keeps the window.
pub fn park_note_window_soon(app: &AppHandle, note_id: &str) {
    let label = note_window_label(note_id);
    let Some(win) = app.get_webview_window(&label) else {
        return;
    };
    let generation = app.state::<AppState>().bump_park_generation(note_id);
    hide_window(&win);
    let _ = app.emit_to(label.clone(), "note:flush-now", ());
    let handle = app.clone();
    let id = note_id.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(PARK_DELAY_MS));
        // A visibility check alone is not enough: a window shown again from a background
        // thread reports itself hidden until the main thread has run the show
        let still_wanted = handle
            .try_state::<AppState>()
            .map(|s| s.park_generation(&id) == generation)
            .unwrap_or(false);
        if !still_wanted {
            return;
        }
        if let Some(win) = handle.get_webview_window(&label) {
            if !win.is_visible().unwrap_or(true) {
                park_note_window(&handle, &id);
            }
        }
    });
}

/// Keeps a note window that was about to be freed: it is being shown again.
pub fn cancel_park(app: &AppHandle, note_id: &str) {
    if let Some(state) = app.try_state::<AppState>() {
        state.bump_park_generation(note_id);
    }
}

/// A docked note tucked into its tab: its window (while it lingers) is never shown.
fn is_tucked(app: &AppHandle, label: &str) -> bool {
    let Some(id) = label.strip_prefix("note-") else {
        return false;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    if state.is_dock_open(id) {
        return false;
    }
    matches!(state.db.get_note(id), Ok(Some(note)) if note.window.dock_side.is_some())
}

/// A tucked tab's size on this edge, logical px: upright on the sides, lying flat on top.
pub fn tab_size(side: DockSide) -> (f64, f64) {
    match side {
        DockSide::Top => (DOCK_HEIGHT, DOCK_WIDTH),
        DockSide::Left | DockSide::Right => (DOCK_WIDTH, DOCK_HEIGHT),
    }
}

/// Places a tab on an edge of the monitor `(mx, my, mw, mh)`: `along` is the wanted
/// position along the edge (y on the sides, x on top), kept clear of the screen corners.
/// Returns the tab's top-left corner, logical px.
pub fn tab_position(side: DockSide, monitor: (f64, f64, f64, f64), along: f64) -> (f64, f64) {
    let (mx, my, mw, mh) = monitor;
    let margin = rail::DOCK_EDGE_MARGIN;
    let clamp_along = |start: f64, extent: f64| {
        along.clamp(start + margin, (start + extent - DOCK_HEIGHT - margin).max(start + margin))
    };
    match side {
        DockSide::Left => (mx, clamp_along(my, mh)),
        DockSide::Right => ((mx + mw - DOCK_WIDTH).max(mx), clamp_along(my, mh)),
        DockSide::Top => (clamp_along(mx, mw), my),
    }
}

/// The monitor a docked note's edge tab sits on, in logical px.
fn dock_monitor_rect(app: &AppHandle, note: &NoteRecord) -> (f64, f64, f64, f64) {
    let (tab_w, tab_h) = tab_size(note.window.dock_side.unwrap_or(DockSide::Right));
    let cx = note.window.x + tab_w * 0.5;
    let cy = note.window.y + tab_h * 0.5;
    if let Ok(monitors) = app.available_monitors() {
        if let Some(m) = monitors.iter().find(|m| {
            let (mx, my, mw, mh) = monitor_logical_rect(m);
            cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
        }) {
            return monitor_logical_rect(m);
        }
    }
    app.primary_monitor()
        .ok()
        .flatten()
        .as_ref()
        .map(monitor_logical_rect)
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0))
}

/// Whether two `(x, y, w, h)` rects share any area.
fn rects_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Gap left between two notes opened out side by side on an edge, logical px.
const OPEN_NOTE_GAP: f64 = 8.0;

/// Slides `bounds` along its edge (x on top, y on a side) to the nearest place on the
/// edge `(start, extent)` where it overlaps none of `others`, sitting just past one of
/// them. Where no such place fits on screen, `bounds` stays as it is.
fn slide_clear_of(
    bounds: (f64, f64, f64, f64),
    others: &[(f64, f64, f64, f64)],
    along_x: bool,
    edge: (f64, f64),
) -> (f64, f64, f64, f64) {
    if !others.iter().any(|other| rects_overlap(bounds, *other)) {
        return bounds;
    }
    let (start, extent) = edge;
    let (pos, size) = if along_x { (bounds.0, bounds.2) } else { (bounds.1, bounds.3) };
    let mut candidates: Vec<f64> = others
        .iter()
        .flat_map(|other| {
            let (o_pos, o_size) = if along_x { (other.0, other.2) } else { (other.1, other.3) };
            [o_pos + o_size + OPEN_NOTE_GAP, o_pos - size - OPEN_NOTE_GAP]
        })
        .filter(|c| *c >= start && *c + size <= start + extent)
        .collect();
    candidates.sort_by(|a, b| {
        (a - pos)
            .abs()
            .partial_cmp(&(b - pos).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    candidates
        .into_iter()
        .map(|c| if along_x { (c, bounds.1, bounds.2, bounds.3) } else { (bounds.0, c, bounds.2, bounds.3) })
        .find(|moved| !others.iter().any(|other| rects_overlap(*moved, *other)))
        .unwrap_or(bounds)
}

/// Where a docked note opens out: beside its tab, slid along the edge just far enough to
/// clear the notes already open on that screen, so several can be open at once.
fn edge_open_place(app: &AppHandle, note: &NoteRecord, side: DockSide) -> (f64, f64, f64, f64) {
    let bounds = edge_open_bounds(app, note, side);
    let state = app.state::<AppState>();
    let screen = dock_monitor_rect(app, note);
    let others: Vec<(f64, f64, f64, f64)> = state
        .dock_open_ids()
        .into_iter()
        .filter(|id| *id != note.id)
        .filter_map(|id| {
            let other = state.db.get_note(&id).ok().flatten()?;
            if dock_monitor_rect(app, &other) != screen {
                return None;
            }
            let win = app.get_webview_window(&note_window_label(&id))?;
            let scale = win.scale_factor().ok()?;
            let pos = win.outer_position().ok()?.to_logical::<f64>(scale);
            let size = win.outer_size().ok()?.to_logical::<f64>(scale);
            Some((pos.x, pos.y, size.width, size.height))
        })
        .collect();
    let (mx, my, mw, mh) = screen;
    match side {
        DockSide::Top => slide_clear_of(bounds, &others, true, (mx, mw)),
        DockSide::Left | DockSide::Right => slide_clear_of(bounds, &others, false, (my, mh)),
    }
}

/// Where a docked note opens out beside its edge: its pre-dock size, level with its tab.
fn edge_open_bounds(app: &AppHandle, note: &NoteRecord, side: DockSide) -> (f64, f64, f64, f64) {
    let (mx, my, mw, mh) = dock_monitor_rect(app, note);
    let bounds = note.window.pre_dock_bounds;
    let width = bounds
        .map(|b| b.width)
        .unwrap_or(note.window.width)
        .max(MIN_NOTE_WIDTH)
        .min(mw);
    let height = bounds
        .map(|b| b.height)
        .unwrap_or(note.window.height)
        .max(MIN_NOTE_HEIGHT)
        .min(mh);
    // Open flush with the edge and level with the tab, nudged only as far as needed to stay
    // on screen
    let (x, y) = match side {
        DockSide::Left => (mx, note.window.y.clamp(my, (my + mh - height).max(my))),
        DockSide::Right => (
            (mx + mw - width).max(mx),
            note.window.y.clamp(my, (my + mh - height).max(my)),
        ),
        DockSide::Top => (note.window.x.clamp(mx, (mx + mw - width).max(mx)), my),
    };
    (x, y, width, height)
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
                    let resized = state.flush_due_window_geometry(std::time::Instant::now());
                    for note_id in resized {
                        keep_dock_open_on_edge(&app, &note_id);
                    }
                }
            }
        }
    });
}

/// A note opened beside its edge was resized: if it was pulled away from its edge (by the
/// border along the edge), it is put back flush with it. Its edge's tabs make room for it.
fn keep_dock_open_on_edge(app: &AppHandle, note_id: &str) {
    let state = app.state::<AppState>();
    if !state.is_dock_open(note_id) {
        return;
    }
    let Some(note) = state.db.get_note(note_id).ok().flatten() else {
        return;
    };
    let Some(side) = note.window.dock_side else {
        return;
    };
    let Some(win) = app.get_webview_window(&note_window_label(note_id)) else {
        return;
    };
    let Ok(scale) = win.scale_factor() else {
        return;
    };
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else {
        return;
    };
    let pos = pos.to_logical::<f64>(scale);
    let size = size.to_logical::<f64>(scale);
    let (mx, my, mw, mh) = dock_monitor_rect(app, &note);
    let (x, y) = flush_with_edge(side, (pos.x, pos.y, size.width, size.height), (mx, my, mw, mh));
    if (x - pos.x).abs() > 0.5 || (y - pos.y).abs() > 0.5 {
        let _ = win.set_position(Position::Logical(LogicalPosition::new(x, y)));
    }
    rail::request_sync(app);
}

/// Where a note opened beside `side` sits so it touches its edge, keeping its place along it.
fn flush_with_edge(
    side: DockSide,
    (x, y, w, h): (f64, f64, f64, f64),
    (mx, my, mw, mh): (f64, f64, f64, f64),
) -> (f64, f64) {
    match side {
        DockSide::Left => (mx, y.clamp(my, (my + mh - h).max(my))),
        DockSide::Right => ((mx + mw - w).max(mx), y.clamp(my, (my + mh - h).max(my))),
        DockSide::Top => (x.clamp(mx, (mx + mw - w).max(mx)), my),
    }
}

/// How long a window waits for its page to show it before it is shown anyway, ms.
const REVEAL_FALLBACK_MS: u64 = 1600;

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
        std::thread::sleep(std::time::Duration::from_millis(REVEAL_FALLBACK_MS));
        if label.starts_with("note-") {
            if let Some(state) = handle.try_state::<AppState>() {
                // Past its start-up either way: opening it again may show it directly
                state.window_started(&label);
                if state.hide_generation.load(Ordering::SeqCst) != hide_gen {
                    if let Some(win) = handle.get_webview_window(&label) {
                        if is_cloaked(&win) {
                            hide_window(&win);
                        }
                    }
                    return;
                }
            }
        }
        if is_tucked(&handle, &label) {
            if let Some(win) = handle.get_webview_window(&label) {
                if is_cloaked(&win) {
                    hide_window(&win);
                }
            }
            return;
        }
        if let Some(win) = handle.get_webview_window(&label) {
            // Its page never said it had drawn its new shape: shown as it is. A window cloaked
            // again since (folded twice in a row) is left to that cloak's own fallback.
            let stale_cloak = cloaked_for(&win).map_or(false, |since| {
                since >= std::time::Duration::from_millis(REVEAL_FALLBACK_MS - 200)
            });
            // Put back in place, as it is: it stayed visible, so it is neither shown nor
            // focused again (that would take the focus from whatever the user is in now)
            let was_cloaked = stale_cloak && uncloak_window(&win).is_some();
            let quiet = take_quiet(&label);
            if was_cloaked || !win.is_visible().unwrap_or(true) {
                if !was_cloaked {
                    if label.starts_with(rail::RAIL_LABEL_PREFIX) {
                        show_without_focus(&win);
                    } else if quiet || !should_focus {
                        raise_without_focus(&win);
                    } else {
                        let _ = win.show();
                        focus_window(&win);
                    }
                }
                // A free note shown this late (its page never revealed it) gets its glass
                // and shadow here
                let free_note = label
                    .strip_prefix("note-")
                    .and_then(|id| handle.try_state::<AppState>()?.db.get_note(id).ok().flatten())
                    .filter(|note| window_wants_shadow(&note.window));
                if let Some(note) = free_note {
                    set_window_backdrop(&win, window_wants_glass(&note.window), true);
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
/// Returns whether the window was shown.
pub fn reveal_window(app: &AppHandle, window: &WebviewWindow) -> bool {
    let label = window.label();
    if label.starts_with(rail::RAIL_LABEL_PREFIX) {
        // Rails never take the focus away from what the user is doing
        show_without_focus(window);
        return true;
    }
    // Taken before any early return: a note that does not appear now must not come up
    // without the focus later, when the user opens it
    let quiet = take_quiet(label);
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
                    if is_cloaked(window) {
                        hide_window(window);
                    }
                    return false;
                }
            }
        }
        if is_tucked(app, label) {
            // Tucked while its page was still starting (another note opened on its edge,
            // or it was docked): it stays hidden until the note is opened
            if let Some(state) = app.try_state::<AppState>() {
                state.window_started(label);
            }
            if is_cloaked(window) {
                hide_window(window);
            }
            return false;
        }
    }
    // Reshaped off the screen (`cloak_window`): its page has drawn the new shape, which goes
    // on screen in one go. It never stopped being visible, so it is not shown again, and
    // focused only if it lost the focus meanwhile: showing and focusing it anew moved the
    // focus through the windows around it, whose shadow and glass blinked with it. A note a
    // reminder brought up is shown without the focus (`raise_without_focus`).
    let cloak = uncloak_window(window);
    let reshaped_in_place = cloak.is_some() && window.is_visible().unwrap_or(false);
    if reshaped_in_place {
        if cloak == Some(true) && !window.is_focused().unwrap_or(true) {
            focus_window(window);
        }
    } else if quiet {
        raise_without_focus(window);
    } else {
        let _ = window.show();
        focus_window(window);
    }
    if label.starts_with("note-") {
        let mut opened_beside_edge = false;
        if let Some(state) = app.try_state::<AppState>() {
            state.window_started(label);
            opened_beside_edge = state.is_dock_open(label.trim_start_matches("note-"));
        }
        // A docked note's tab stays on its rail until the note window is really on screen
        if opened_beside_edge {
            rail::request_sync_after_show(app, label);
        } else {
            rail::request_sync(app);
        }
    }
    true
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

    let state = app.state::<AppState>();

    if let Some(rails) = app.try_state::<rail::RailState>() {
        rails.unhide(&note.id);
    }

    if let Some(existing) = app.get_webview_window(&label) {
        // Shown again: a pending free of this window is called off
        cancel_park(app, &note.id);
        let still_starting = note.window.dock_side.is_some()
            && state.is_dock_open(&note.id)
            && state.is_window_starting(&label)
            && !existing.is_visible().unwrap_or(true);
        if still_starting {
            // Opened twice in a row (a double-click on its tab): the window is still
            // starting up and shows itself once its page has painted
            return Ok(());
        }
        if let Some(side) = note.window.dock_side {
            // A window still waiting to be freed (just docked or tucked) may sit at its old
            // free-note place: put it beside its edge before showing it. Marked open first
            // so these moves are not saved over the tab position.
            let (x, y, w, h) = edge_open_place(app, note, side);
            state.set_dock_open(&note.id, true);
            // No glass or shadow beside the edge (they showed as a grey box). Switched
            // before the resize: the shadow comes with the window's invisible resize frame,
            // so switching it after would leave the page bigger than `w` x `h` by that frame
            set_window_glass(&existing, false);
            // Resizable from its borders and corners, like a free note
            let _ = existing.set_resizable(true);
            let _ = existing.set_min_size(Some(Size::Logical(LogicalSize::new(
                MIN_NOTE_WIDTH,
                MIN_NOTE_HEIGHT,
            ))));
            let _ = existing.set_size(Size::Logical(LogicalSize::new(w, h)));
            let _ = existing.set_position(Position::Logical(LogicalPosition::new(x, y)));
            let _ = existing.set_always_on_top(true);
            // Only its own slide out of the tab
            set_window_transitions(&existing, false);
        }
        let _ = existing.unminimize();
        if take_quiet(&label) {
            // Brought up by a reminder: in front, but the focus stays where the user is
            raise_without_focus(&existing);
        } else {
            let _ = existing.show();
            focus_window(&existing);
            // Opened by the user: on top, its tab gone, even if Windows kept the focus away
            set_behind(&existing, false);
        }
        if note.window.dock_side.is_some() {
            // On top already (set with its place above), unless a reminder brought it up
            // without the focus: then it stacks like any window until the user clicks it.
            // The page kept its tucked (invisible) frame while hidden: now that it shows
            // again, it plays the opening; its tab goes away once the window is visible
            let _ = app.emit_to(label.as_str(), "note:dock-shown", ());
            rail::request_sync_after_show(app, &label);
        }
        return Ok(());
    }
    if let Some(rails) = app.try_state::<rail::RailState>() {
        rails.take_parked(&note.id);
    }

    // A docked note only gets a window while it is opened out beside its edge;
    // when tucked, its tab is drawn by the shared edge rail instead.
    let dock_open_bounds = note
        .window
        .dock_side
        .map(|side| edge_open_place(app, note, side));
    let is_docked = dock_open_bounds.is_some();
    let is_collapsed = note.window.is_collapsed && !is_docked;

    let (width, height, min_w, min_h) = if let Some((_, _, w, h)) = dock_open_bounds {
        (w, h, MIN_NOTE_WIDTH, MIN_NOTE_HEIGHT)
    } else if is_collapsed {
        (
            COLLAPSED_WIDTH,
            COLLAPSED_HEIGHT,
            COLLAPSED_WIDTH,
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

    let (x, y) = match dock_open_bounds {
        Some((dx, dy, _, _)) => (dx, dy),
        None => clamp_bounds_to_monitor(app, note.window.x, note.window.y, width, height),
    };
    if is_docked {
        // Before the window exists, so its first Move/Resize events are not persisted
        state.set_dock_open(&note.id, true);
    }

    let title = if note.title.trim().is_empty() {
        "Stash Note".to_string()
    } else {
        note.title.clone()
    };

    let url = WebviewUrl::App(format!("note.html?id={}", note.id).into());

    let window = stash_window_builder(app, &label, url)
        .title(title)
        .inner_size(width, height)
        .position(x, y)
        .min_inner_size(min_w, min_h)
        .decorations(false)
        .transparent(true)
        .visible(false)
        .shadow(window_wants_shadow(&note.window))
        .skip_taskbar(true)
        .always_on_top(note.window.is_pinned || is_docked)
        .resizable(!is_collapsed)
        .build()
        .map_err(|e| {
            state.set_dock_open(&note.id, false);
            format!("Failed to create note window: {e}")
        })?;
    if is_docked {
        rail::request_sync(app);
    }

    if window_wants_glass(&note.window) {
        apply_window_vibrancy(&window);
    }
    set_window_outline(&window, window_wants_shadow(&note.window));
    set_window_transitions(&window, !is_docked);
    state.window_starting(&label);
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
                if state.is_dock_open(&tracked_id) {
                    return;
                }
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
                if state.is_dock_open(&tracked_id) {
                    // Resized by hand beside its edge: it opens at this size next time. The
                    // size the app gives it before showing it (fitted to this screen) is not
                    // the user's and is never saved.
                    if win.is_visible().unwrap_or(false) {
                        state.schedule_dock_open_size(&tracked_id, lw, lh);
                    }
                    return;
                }
                state.schedule_window_size(&tracked_id, lw, lh);
            }
        }
        WindowEvent::Focused(focused) => {
            // A note opened beside its edge is on top of everything only while the user is
            // in it. Once the user moves on to another program it steps behind that program
            // and stacks like any window: still in sight wherever that program does not cover
            // it, so files and text can still be dragged into it. Clicked again, it is on top
            // again. Stash's own windows (the Hub, a menu or dialog of this note) do not count,
            // and neither does a quick Alt+Tab there and back. A note the user pinned stays.
            let Some(win) = app_handle.get_webview_window(&tracked_label) else {
                return;
            };
            if !is_unpinned_edge_note(&win) {
                return;
            }
            if *focused {
                let _ = win.set_always_on_top(true);
                set_behind(&win, false);
                return;
            }
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(STEP_BEHIND_AFTER_MS));
                // Checked and done in one go on the main thread, where focus changes are
                // handled too: a click back into the note in between always wins
                let target = win.clone();
                on_main_thread(&win, move || {
                    if !is_unpinned_edge_note(&target) || target.is_focused().unwrap_or(false) {
                        return;
                    }
                    if let Some(front) = other_program_in_front() {
                        step_behind(&target, front);
                        set_behind(&target, true);
                    }
                });
            });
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
        WindowEvent::CloseRequested { api, .. } => {
            // A "keep open" note ignores OS-level close requests such as Alt+F4.
            // App-driven closes (archive, trash, delete, the X button after keep-open is off)
            // first mark the note closed, archived or trashed, so they are let through.
            let state = app_handle.state::<AppState>();
            if state.is_exiting.load(Ordering::SeqCst) {
                return;
            }
            let parked = app_handle
                .try_state::<rail::RailState>()
                .map_or(false, |rails| rails.is_parked(&tracked_id));
            if parked {
                // Closed by the app (hide all, tuck, dock): the note itself stays open
                return;
            }
            if let Ok(Some(note)) = state.db.get_note(&tracked_id) {
                let keep = note.window.keep_open
                    && note.window.is_open
                    && !note.is_archived
                    && note.deleted_at.is_none();
                if keep {
                    api.prevent_close();
                }
            }
        }
        WindowEvent::Destroyed => {
            // Flush any pending Move/Resize before closing or exiting so last geometry is never lost.
            let state = app_handle.state::<AppState>();
            state.flush_window_geometry(&tracked_id);
            state.set_dock_open(&tracked_id, false);
            state.window_started(&tracked_label);
            // Closed while off the screen (folded and closed at once): a window opened for
            // this note later must not count as cloaked
            forget_cloak(&tracked_label);
            take_quiet(&tracked_label);
            behind_labels()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&tracked_label);
            state
                .window_open_generation
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&tracked_label);
            // Preserve `is_open = true` during app exit / OS reboot so notes reopen automatically.
            if state.is_exiting.load(Ordering::SeqCst) {
                return;
            }
            // Freed by the app, not closed by the user: the note stays open
            let parked = app_handle
                .try_state::<rail::RailState>()
                .map_or(false, |rails| rails.take_parked(&tracked_id));
            if parked {
                rail::request_sync(&app_handle);
                return;
            }
            let _ = state.db.set_window_open(&tracked_id, false);
            emit_notes_changed(&app_handle);
        }
        _ => {}
    });

    Ok(())
}

/// Startup. Signing in (`--autostart`) brings back every note left open; starting Stash
/// by hand opens the Hub instead, and the notes left open are closed (they open from
/// the Hub again), except "keep open" notes, which cannot be closed. Docked notes keep
/// their edge tabs either way.
pub fn restore_open_windows(app: &AppHandle, launched_by_hand: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let total = state.db.count_notes()?;

    if total == 0 {
        let welcome = state.seed_welcome_note()?;
        open_note_window(app, &welcome)?;
        if launched_by_hand {
            open_hub_window(app)?;
        }
        return Ok(());
    }

    let notes = state.db.list_notes()?;
    let open_notes: Vec<NoteRecord> = notes
        .into_iter()
        .filter(|n| n.window.is_open && !n.is_archived && n.deleted_at.is_none())
        .collect();

    if launched_by_hand {
        let (kept, closed): (Vec<NoteRecord>, Vec<NoteRecord>) = open_notes
            .into_iter()
            .filter(|n| n.window.dock_side.is_none())
            .partition(|n| n.window.keep_open);
        for note in &closed {
            let _ = state.db.set_window_open(&note.id, false);
        }
        for note in &kept {
            let _ = open_note_window(app, note);
        }
        rail::request_sync(app);
        open_hub_window(app)?;
        emit_notes_changed(app);
        return Ok(());
    }

    // At sign-in every note left open comes back (no window limit here)
    reopen_open_notes(app, open_notes, usize::MAX);
    rail::request_sync(app);

    Ok(())
}

/// At most this many note windows are brought back by "show hidden notes".
/// Each window is a WebView of its own (~40 MB), so hundreds would cost gigabytes.
pub const MAX_REOPENED_WINDOWS: usize = 10;

/// Which free notes get their window back: the ones already on screen, then the most
/// recently edited, up to `limit` windows in all. Returns (reopen, close) note indexes.
fn pick_notes_to_reopen(notes: &[(bool, &str)], limit: usize) -> (Vec<usize>, Vec<usize>) {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    // On-screen first, then newest `updated_at` (ISO-8601 strings sort by time)
    order.sort_by(|&a, &b| {
        notes[b]
            .0
            .cmp(&notes[a].0)
            .then_with(|| notes[b].1.cmp(notes[a].1))
    });
    let mut reopen = Vec::new();
    let mut close = Vec::new();
    for idx in order {
        // A window that is still on screen is never taken away, even past the limit
        if notes[idx].0 || reopen.len() < limit {
            reopen.push(idx);
        } else {
            close.push(idx);
        }
    }
    (reopen, close)
}

/// Brings back notes marked open. Docked notes return as tabs on their edge rail (one shared
/// window per edge). Free notes get windows, at most `limit`; the rest are marked closed,
/// so the Hub shows them as closed and the next start does not open them.
fn reopen_open_notes(app: &AppHandle, notes: Vec<NoteRecord>, limit: usize) {
    let state = app.state::<AppState>();
    let free: Vec<NoteRecord> = notes
        .into_iter()
        .filter(|n| n.window.dock_side.is_none())
        .collect();
    let keys: Vec<(bool, &str)> = free
        .iter()
        .map(|n| {
            let on_screen = app
                .get_webview_window(&note_window_label(&n.id))
                .map_or(false, |w| w.is_visible().unwrap_or(false));
            (on_screen, n.updated_at.as_str())
        })
        .collect();
    let (reopen, close) = pick_notes_to_reopen(&keys, limit);

    for idx in reopen {
        let _ = open_note_window(app, &free[idx]);
    }
    for idx in close {
        let id = &free[idx].id;
        let _ = state.db.set_window_open(id, false);
        // A hidden window still waiting to be freed goes away with it
        if let Some(win) = app.get_webview_window(&note_window_label(id)) {
            let _ = win.close();
        }
    }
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

pub fn set_note_keep_open(
    app: &AppHandle,
    note_id: &str,
    keep_open: bool,
) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    record.window.keep_open = keep_open;
    state.db.update_window_state(note_id, &record.window)?;

    emit_note_updated(app, &record);
    Ok(record)
}

pub fn set_note_obscured(
    app: &AppHandle,
    note_id: &str,
    obscured: bool,
) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    record.window.is_obscured = obscured;
    state.db.update_window_state(note_id, &record.window)?;

    // The Hub hides or shows its preview of the note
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

    // A note at a screen edge is never collapsed: it is opened out or tucked into its tab
    if record.window.dock_side.is_some() {
        return Ok(record);
    }

    let (target_width, target_height) = if collapsed && !record.window.is_collapsed {
        record.window.pre_collapse_height = Some(record.window.height.max(MIN_NOTE_HEIGHT));
        record.window.is_collapsed = true;
        (COLLAPSED_WIDTH, COLLAPSED_HEIGHT)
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
        if record.window.is_collapsed {
            (COLLAPSED_WIDTH, COLLAPSED_HEIGHT)
        } else {
            (
                record.window.width.max(MIN_NOTE_WIDTH),
                record.window.height.max(MIN_NOTE_HEIGHT),
            )
        }
    };

    state.db.update_window_state(note_id, &record.window)?;

    // A note on screen is taken off the screen (cloaked, not hidden) while its window changes
    // shape, and put back once its page has drawn the pill (or the note): the old shape goes
    // and the new one comes in a single step, glass, shadow, rounded corners and note
    // together. Hiding it instead stopped the page drawing, so the window came back with its
    // old picture and then redrew (with Windows' fade out and in, it looked like closing
    // twice); a fold played inside the window left the shadow outlining the empty rest of
    // it, and turning the shadow off for it made the window jump.
    if let Some(win) = win {
        let shown = win.is_visible().unwrap_or(false) && !is_cloaked(&win);
        if shown {
            cloak_window(&win);
        }
        // Off the screen: the pill has a shadow but no glass, the note both. Queued behind
        // the cloak (the glass is switched at once otherwise, while the note still shows)
        let glass = window_wants_glass(&record.window);
        let for_backdrop = win.clone();
        on_main_thread(&win, move || set_window_backdrop(&for_backdrop, glass, true));
        // One size change, straight to the new shape: the frame (resizable or not) is set
        // first, and the note's larger minimum only once the window is already that large
        // (set first, it grew the pill to the minimum size on its way to the note's)
        if collapsed {
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                COLLAPSED_WIDTH,
                COLLAPSED_HEIGHT,
            ))));
            let _ = win.set_resizable(false);
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_width, target_height)));
        } else {
            let _ = win.set_resizable(true);
            let _ = win.set_size(Size::Logical(LogicalSize::new(target_width, target_height)));
            let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
                MIN_NOTE_WIDTH,
                MIN_NOTE_HEIGHT,
            ))));
        }
        if shown {
            // The page puts it back (`reveal_window`) once it has drawn its new shape
            schedule_reveal_fallback(app, label, true);
        }
    }

    emit_note_updated(app, &record);
    Ok(record)
}

/// A docked note's window (opened beside its edge, or still lingering hidden after a tuck)
/// turns into a free note at `(x, y, width, height)`. It is taken off the screen
/// (`cloak_window`) while it moves, resizes and gets its glass and shadow, and its page puts
/// it back once it has drawn the free note. Hidden instead, it drew nothing meanwhile and
/// came back as an empty glass box over the whole note, faded in by Windows, before the
/// note itself appeared.
fn reshape_off_screen_as_free_note(
    app: &AppHandle,
    win: &WebviewWindow,
    (x, y, width, height): (f64, f64, f64, f64),
    window_state: &NoteWindowState,
) {
    cloak_window(win);
    // A free note gets its glass and shadow now, off the screen: turning either on once it
    // shows jolted it or left an empty shadow outline. Before the resize: the shadow comes
    // with the window's invisible resize frame, so turning it on after `set_size` would
    // shrink the page by that frame (the page would never reach the size it waits for, and
    // the smaller size would be saved as the note's). Queued behind the cloak: the glass is
    // switched at once otherwise, while the note still shows beside its edge.
    let glass = window_wants_glass(window_state);
    let for_backdrop = win.clone();
    on_main_thread(win, move || set_window_backdrop(&for_backdrop, glass, true));
    let _ = win.set_resizable(true);
    let _ = win.set_min_size(Some(Size::Logical(LogicalSize::new(
        MIN_NOTE_WIDTH,
        MIN_NOTE_HEIGHT,
    ))));
    let _ = win.set_size(Size::Logical(LogicalSize::new(width, height)));
    let _ = win.set_position(Position::Logical(LogicalPosition::new(x, y)));
    let _ = win.set_always_on_top(window_state.is_pinned);
    // A window still lingering hidden must be shown (off the screen) for its page to draw.
    // Windows' own fades come back for the free note when it is uncloaked.
    if !win.is_visible().unwrap_or(false) {
        let _ = win.show();
    }
    schedule_reveal_fallback(app, win.label().to_string(), true);
}

pub fn set_note_docked(
    app: &AppHandle,
    note_id: &str,
    side: Option<DockSide>,
) -> Result<NoteRecord, String> {
    let label = note_window_label(note_id);
    let win = app.get_webview_window(&label);

    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    // The screen the note is on: its window's, or for a tucked tab the tab's
    let (mx, my, mw, mh) = match win.as_ref().and_then(|w| w.current_monitor().ok().flatten()) {
        Some(m) => monitor_logical_rect(&m),
        None if record.window.dock_side.is_some() => dock_monitor_rect(app, &record),
        None => app
            .primary_monitor()
            .ok()
            .flatten()
            .as_ref()
            .map(monitor_logical_rect)
            .unwrap_or((0.0, 0.0, 1920.0, 1080.0)),
    };

    // Docking, undocking or switching edges never leaves the note opened beside an edge
    state.set_dock_open(note_id, false);
    if let Some(rails) = app.try_state::<rail::RailState>() {
        rails.unhide(note_id);
    }

    match side {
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

            // Keep the note's place along the new edge: its y on a side, its x on top
            let along = match dock_side {
                DockSide::Top => record.window.x,
                DockSide::Left | DockSide::Right => record.window.y,
            };
            let (tab_x, tab_y) = tab_position(dock_side, (mx, my, mw, mh), along);
            record.window.dock_side = Some(dock_side);
            record.window.is_collapsed = false;
            record.window.x = tab_x;
            record.window.y = tab_y;
            state.db.update_window_state(note_id, &record.window)?;

            // The note becomes a tab on the shared edge rail: its own window is freed
            park_note_window_soon(app, note_id);
        }
        None => {
            if record.window.dock_side.is_none() {
                // Already free (detach asked twice in a row): nothing to change
                return Ok(record);
            }
            record.window.dock_side = None;
            record.window.is_open = true;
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
            state.db.update_window_state(note_id, &record.window)?;
            state.db.set_window_open(note_id, true)?;

            match win {
                // Opened beside its edge: the same window becomes a free note.
                Some(win) => {
                    cancel_park(app, note_id);
                    reshape_off_screen_as_free_note(
                        app,
                        &win,
                        (cx, cy, bounds.width, bounds.height),
                        &record.window,
                    );
                }
                // Detached straight from its tab: it gets a window again
                None => open_note_window(app, &record)?,
            }
        }
    }

    emit_note_updated(app, &record);
    Ok(record)
}

/// Opens a docked note out beside its edge (`open = true`) or tucks it back into its tab.
/// The note stays docked throughout. While open it has a window of its own; tucked, the
/// window is freed and the edge rail draws its tab.
pub fn set_note_dock_open(
    app: &AppHandle,
    note_id: &str,
    open: bool,
) -> Result<NoteRecord, String> {
    let state = app.state::<AppState>();
    state.flush_window_geometry(note_id);
    let mut record = state
        .db
        .get_note(note_id)?
        .ok_or_else(|| "Note not found".to_string())?;

    if record.window.dock_side.is_none() {
        state.set_dock_open(note_id, false);
        return Ok(record);
    }

    if open {
        if !record.window.is_open {
            record.window.is_open = true;
            state.db.set_window_open(note_id, true)?;
        }
        open_note_window(app, &record)?;
    } else {
        state.set_dock_open(note_id, false);
        if let Some(rails) = app.try_state::<rail::RailState>() {
            rails.unhide(note_id);
        }
        park_note_window_soon(app, note_id);
    }
    rail::request_sync(app);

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

/// Brings back the notes hidden by "hide all": the ones still marked open, at most
/// `MAX_REOPENED_WINDOWS` windows (newest first). Notes the user closed stay closed.
/// With no open note at all it opens the Hub instead.
pub fn show_all_notes(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    // Cancels any window still waiting to be freed by a recent "hide all"
    state.hide_generation.fetch_add(1, Ordering::SeqCst);
    if let Some(rails) = app.try_state::<rail::RailState>() {
        rails.unhide_all();
    }
    let open_notes: Vec<NoteRecord> = state
        .db
        .list_notes()?
        .into_iter()
        .filter(|n| n.window.is_open && !n.is_archived && n.deleted_at.is_none())
        .collect();

    if open_notes.is_empty() {
        return open_hub_window(app);
    }

    // Docked notes are tabs on their edge rail. Only a note that is opened beside its edge
    // gets its window back; a tucked note's hidden window is about to be freed.
    for note in open_notes.iter().filter(|n| n.window.dock_side.is_some()) {
        if state.is_dock_open(&note.id) {
            let label = note_window_label(&note.id);
            if let Some(win) = app.get_webview_window(&label) {
                cancel_park(app, &note.id);
                let _ = win.show();
                rail::request_sync_after_show(app, &label);
            }
        }
    }
    reopen_open_notes(app, open_notes, MAX_REOPENED_WINDOWS);

    emit_notes_changed(app);
    Ok(())
}

/// Hides every note and edge tab. The windows are then freed (memory goes back to the
/// system); the notes stay open and return with "show all" or at the next start.
pub fn hide_all_notes(app: &AppHandle) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Ok(());
    };
    let generation = state.hide_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(rails) = app.try_state::<rail::RailState>() {
        // Hide today's tabs only: a note docked or tucked later still shows its tab
        let docked: Vec<String> = state
            .db
            .list_docked_tabs()
            .unwrap_or_default()
            .into_iter()
            .map(|tab| tab.id)
            .collect();
        rails.hide_tabs(docked);
    }
    let note_ids: Vec<String> = app
        .webview_windows()
        .keys()
        .filter_map(|k| k.strip_prefix("note-").map(str::to_string))
        .collect();

    for note_id in &note_ids {
        if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
            hide_window(&win);
            // Let the note save what was just typed before its window goes away
            let _ = app.emit_to(note_window_label(note_id), "note:flush-now", ());
        }
    }
    rail::request_sync(app);

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(PARK_DELAY_MS));
        let Some(state) = handle.try_state::<AppState>() else {
            return;
        };
        // "Show all" (or another "hide all") came in between: leave the windows to it
        if state.hide_generation.load(Ordering::SeqCst) != generation {
            return;
        }
        for note_id in note_ids {
            let Some(win) = handle.get_webview_window(&note_window_label(&note_id)) else {
                continue;
            };
            if win.is_visible().unwrap_or(true) {
                continue;
            }
            state.set_dock_open(&note_id, false);
            park_note_window(&handle, &note_id);
        }
    });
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
    if note.window.dock_side.is_some() {
        return dock_monitor_rect(app, note);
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
        // Tabs are spread along the edge: down a side, or across the top
        let (edge_start, edge_extent) = match side {
            Some(DockSide::Top) => (mx, mw),
            _ => (my, mh),
        };
        let min_along = edge_start + rail::DOCK_EDGE_MARGIN;
        let max_along = (edge_start + edge_extent - DOCK_HEIGHT - rail::DOCK_EDGE_MARGIN).max(min_along);
        let step = if total_in_group > 1 {
            let natural =
                ((max_along - min_along) / (total_in_group - 1) as f64).min(DOCK_HEIGHT + 10.0);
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

                    let along = (min_along + (idx as f64) * step).clamp(min_along, max_along);
                    let (dock_x, dock_y) = tab_position(dock_side, (mx, my, mw, mh), along);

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
            state.set_dock_open(&record.id, false);

            match (side, win) {
                // Tabs live on the shared edge rail: the note's own window is freed
                (Some(_), _) => park_note_window_soon(app, &record.id),
                (None, Some(win)) => {
                    cancel_park(app, &record.id);
                    reshape_off_screen_as_free_note(
                        app,
                        &win,
                        (target_x, target_y, target_w, target_h),
                        &record.window,
                    );
                }
                // A tucked tab turns back into a free note with a window of its own
                (None, None) => {
                    let _ = open_note_window(app, &record);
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
        focus_window(&win);
        return Ok(());
    }

    let locale = app
        .try_state::<AppState>()
        .map(|state| state.db.get_app_locale())
        .unwrap_or_else(|| "tr".to_string());
    let hub_title = hub_window_title(&locale);
    let window = stash_window_builder(app, "hub", WebviewUrl::App("hub.html".into()))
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
    let record = crate::note_ops::set_archived(&state.db, note_id, archived)?;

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
    let record = crate::note_ops::move_to_trash(&state.db, note_id)?;

    if let Some(win) = app.get_webview_window(&note_window_label(note_id)) {
        let _ = win.close();
    }

    emit_note_updated(app, &record);
    Ok(record)
}

#[cfg(test)]
mod reopen_tests {
    use super::{
        flush_with_edge, pick_notes_to_reopen, rects_overlap, slide_clear_of, window_wants_glass,
        window_wants_shadow, OPEN_NOTE_GAP,
    };
    use crate::models::{DockSide, NoteWindowState};

    fn window_state(collapsed: bool, dock_side: Option<&str>) -> NoteWindowState {
        let dock = dock_side.map_or("null".to_string(), |side| format!("\"{side}\""));
        serde_json::from_str(&format!(
            r#"{{"x": 0.0, "y": 0.0, "width": 340.0, "height": 370.0, "is_pinned": false,
                "is_open": true, "is_collapsed": {collapsed}, "is_locked": false,
                "dock_side": {dock}, "opacity": 0.9, "font_scale": 1.0}}"#
        ))
        .unwrap()
    }

    #[test]
    fn only_an_expanded_free_note_has_glass_and_a_pill_keeps_its_shadow() {
        let free = window_state(false, None);
        assert!(window_wants_glass(&free) && window_wants_shadow(&free));

        // The pill: its corners showed the glass as pale edges, the shadow stays
        let pill = window_state(true, None);
        assert!(!window_wants_glass(&pill) && window_wants_shadow(&pill));

        // Beside a screen edge: neither (they showed as a grey box)
        let docked = window_state(false, Some("right"));
        assert!(!window_wants_glass(&docked) && !window_wants_shadow(&docked));
    }

    #[test]
    fn a_resized_edge_note_goes_back_flush_with_its_edge() {
        let screen = (0.0, 0.0, 1920.0, 1040.0);
        // Right edge: shrunk from its right border, it moves back against the edge
        assert_eq!(
            flush_with_edge(DockSide::Right, (1500.0, 200.0, 300.0, 400.0), screen),
            (1620.0, 200.0)
        );
        // Top edge: its top border pulled down, it goes back up and keeps its x
        assert_eq!(
            flush_with_edge(DockSide::Top, (700.0, 60.0, 360.0, 300.0), screen),
            (700.0, 0.0)
        );
        // Left edge: grown past the bottom of the screen, it stays on screen
        assert_eq!(
            flush_with_edge(DockSide::Left, (30.0, 900.0, 340.0, 400.0), screen),
            (0.0, 640.0)
        );
    }

    #[test]
    fn a_note_opened_next_to_an_open_one_slides_clear_of_it() {
        // Two notes on the top edge of a 1920 px screen: the left one is open at 45..400
        let open = [(45.0, 0.0, 355.0, 340.0)];
        let wanted = (358.0, 0.0, 356.0, 340.0);
        let placed = slide_clear_of(wanted, &open, true, (0.0, 1920.0));
        assert_eq!(placed, (400.0 + OPEN_NOTE_GAP, 0.0, 356.0, 340.0));

        // Already clear: stays beside its tab
        let far = (900.0, 0.0, 356.0, 340.0);
        assert_eq!(slide_clear_of(far, &open, true, (0.0, 1920.0)), far);

        // Down a side, with no room after the open note it goes before it
        let side_open = [(1600.0, 700.0, 320.0, 340.0)];
        let wanted = (1600.0, 650.0, 320.0, 300.0);
        let placed = slide_clear_of(wanted, &side_open, false, (0.0, 1080.0));
        assert_eq!(placed.1, 700.0 - 300.0 - OPEN_NOTE_GAP);

        // No room anywhere: it opens over the other one rather than off screen
        let full = [(0.0, 0.0, 1920.0, 340.0)];
        let wanted = (500.0, 0.0, 356.0, 340.0);
        assert_eq!(slide_clear_of(wanted, &full, true, (0.0, 1920.0)), wanted);
    }

    #[test]
    fn rects_overlap_only_when_they_share_area() {
        // A top-edge note at the right end of a 1920 px screen, and a right-edge note at the top
        let top = (1500.0, 0.0, 360.0, 300.0);
        let right = (1600.0, 60.0, 320.0, 280.0);
        assert!(rects_overlap(top, right));
        // Further down the right edge they no longer meet; touching edges do not count
        assert!(!rects_overlap(top, (1600.0, 400.0, 320.0, 280.0)));
        assert!(!rects_overlap(top, (1600.0, 300.0, 320.0, 280.0)));
    }

    #[test]
    fn reopens_newest_notes_up_to_the_limit_and_keeps_on_screen_ones() {
        let notes = [
            (false, "2026-12-01T10:00:00.000Z"),
            (false, "2026-12-09T10:00:00.000Z"),
            (true, "2026-01-01T10:00:00.000Z"),
            (false, "2026-12-05T10:00:00.000Z"),
        ];
        let (reopen, close) = pick_notes_to_reopen(&notes, 2);
        // On-screen window first, then the newest hidden one
        assert_eq!(reopen, vec![2, 1]);
        assert_eq!(close, vec![3, 0]);

        // A window still on screen is never closed, even past the limit
        let crowded = [(true, "a"), (true, "b"), (false, "c")];
        let (reopen, close) = pick_notes_to_reopen(&crowded, 1);
        assert_eq!(reopen.len(), 2);
        assert_eq!(close, vec![2]);
    }
}
