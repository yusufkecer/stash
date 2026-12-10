import { stashApi } from "@/lib/tauri";
import type { NoteWindowState } from "@/lib/types";

/** Window sizes the backend gives a note (logical px = CSS px): see `windows/mod.rs`. */
export const COLLAPSED_SIZE = { width: 204, height: 40 };
export const MIN_NOTE_SIZE = { width: 256, height: 190 };
/** Longest wait for a reshaped window's first frame before it is put back anyway. */
export const RESHAPE_REVEAL_TIMEOUT_MS = 300;

/** The window size the backend gives a note in this state. */
export function noteWindowSize(state: NoteWindowState) {
  if (state.is_collapsed && !state.dock_side) return COLLAPSED_SIZE;
  return {
    width: Math.max(state.width, MIN_NOTE_SIZE.width),
    height: Math.max(state.height, MIN_NOTE_SIZE.height),
  };
}

/** Two frames: the second runs once the frame drawn after the first has gone out. */
export function afterNextPaint(run: () => void) {
  let frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(run);
  });
  return () => cancelAnimationFrame(frame);
}

/**
 * The backend took this window off the screen (cloaked it: still visible to Windows and the
 * WebView, so the page keeps drawing) while it changed shape. It is put back once the page
 * has the new size and has drawn a frame at it, so the old shape or a half-drawn frame
 * never reaches the screen. A timer puts it back regardless if no frame comes.
 * Returns a cancel function, which says whether the window was still waiting.
 */
export function revealOnceReshaped(expected: { width: number; height: number }) {
  let done = false;
  let waitingForPaint = false;
  let cancelPaint = () => {};
  const sized = () =>
    Math.abs(window.innerWidth - expected.width) <= 2 &&
    Math.abs(window.innerHeight - expected.height) <= 2;
  const stop = () => {
    done = true;
    cancelPaint();
    window.clearTimeout(timer);
    window.removeEventListener("resize", check);
  };
  const reveal = () => {
    if (done) return;
    stop();
    void stashApi.revealCurrentWindow();
  };
  function check() {
    if (done) return;
    if (!sized()) {
      // Moved off the size again before the frame went out: wait for it once more
      if (waitingForPaint) cancelPaint();
      waitingForPaint = false;
      return;
    }
    if (waitingForPaint) return;
    waitingForPaint = true;
    cancelPaint = afterNextPaint(reveal);
  }
  const timer = window.setTimeout(reveal, RESHAPE_REVEAL_TIMEOUT_MS);
  window.addEventListener("resize", check);
  check();
  return () => {
    const wasWaiting = !done;
    stop();
    return wasWaiting;
  };
}
