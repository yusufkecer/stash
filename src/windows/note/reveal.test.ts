import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { RESHAPE_REVEAL_TIMEOUT_MS, noteWindowSize, revealOnceReshaped } from "./reveal";

function setWindowSize(width: number, height: number) {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
  Object.defineProperty(window, "innerHeight", { configurable: true, value: height });
}

function resizeTo(width: number, height: number) {
  setWindowSize(width, height);
  window.dispatchEvent(new Event("resize"));
}

const PILL = { width: 204, height: 40 };
/** Long enough for two animation frames, far short of the fallback timer. */
const TWO_FRAMES_MS = 40;

describe("revealOnceReshaped", () => {
  let reveal: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    // Timers and frames on a fake clock: the test drives time, so no real delay can make
    // the fallback timer win or lose a race
    vi.useFakeTimers({
      toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"],
    });
    reveal = vi.spyOn(stashApi, "revealCurrentWindow").mockResolvedValue(true);
    setWindowSize(320, 360);
  });

  afterEach(() => {
    reveal.mockRestore();
    vi.useRealTimers();
    setWindowSize(1024, 768);
  });

  it("puts the window back only once it has the new size and a frame was drawn at it", () => {
    revealOnceReshaped(PILL);
    // Still the note's size: stays off the screen
    vi.advanceTimersByTime(RESHAPE_REVEAL_TIMEOUT_MS - TWO_FRAMES_MS - 10);
    expect(reveal).not.toHaveBeenCalled();

    resizeTo(204, 40);
    // Not before the frame at the new size has gone out
    expect(reveal).not.toHaveBeenCalled();
    vi.advanceTimersByTime(TWO_FRAMES_MS);
    expect(reveal).toHaveBeenCalledTimes(1);

    // Nothing more later: the fallback timer was stopped
    vi.advanceTimersByTime(5000);
    expect(reveal).toHaveBeenCalledTimes(1);
  });

  it("waits again when the size moves off before the frame goes out", () => {
    revealOnceReshaped(PILL);
    resizeTo(204, 40);
    // The window frame changes and the page grows again before the next frame
    resizeTo(220, 49);
    vi.advanceTimersByTime(TWO_FRAMES_MS);
    expect(reveal).not.toHaveBeenCalled();

    resizeTo(204, 40);
    vi.advanceTimersByTime(TWO_FRAMES_MS);
    expect(reveal).toHaveBeenCalledTimes(1);
  });

  it("puts the window back when it already has the size (a detach that keeps it)", () => {
    setWindowSize(204, 40);
    revealOnceReshaped(PILL);
    vi.advanceTimersByTime(TWO_FRAMES_MS);
    expect(reveal).toHaveBeenCalledTimes(1);
  });

  it("puts the window back after the fallback time if the size never comes", () => {
    revealOnceReshaped(PILL);
    vi.advanceTimersByTime(RESHAPE_REVEAL_TIMEOUT_MS - 1);
    expect(reveal).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(reveal).toHaveBeenCalledTimes(1);
  });

  it("cancelling says whether it was still waiting, and nothing is shown after", () => {
    const cancel = revealOnceReshaped(PILL);
    expect(cancel()).toBe(true);
    resizeTo(204, 40);
    vi.advanceTimersByTime(5000);
    expect(reveal).not.toHaveBeenCalled();

    const cancelDone = revealOnceReshaped(PILL);
    vi.advanceTimersByTime(TWO_FRAMES_MS);
    expect(reveal).toHaveBeenCalledTimes(1);
    expect(cancelDone()).toBe(false);
  });
});

describe("noteWindowSize", () => {
  const window = {
    width: 320,
    height: 360,
    is_collapsed: false,
    dock_side: null,
  } as unknown as Parameters<typeof noteWindowSize>[0];

  it("is the pill for a folded free note and the note's size otherwise", () => {
    expect(noteWindowSize({ ...window, is_collapsed: true })).toEqual(PILL);
    expect(noteWindowSize(window)).toEqual({ width: 320, height: 360 });
    // A docked note is never a pill
    expect(noteWindowSize({ ...window, is_collapsed: true, dock_side: "right" })).toEqual({
      width: 320,
      height: 360,
    });
  });

  it("never asks for less than the smallest note", () => {
    expect(noteWindowSize({ ...window, width: 100, height: 50 })).toEqual({
      width: 256,
      height: 190,
    });
  });
});
