import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { useEdgeDockDrag } from "./useEdgeDockDrag";

function Harness({ onDock }: { onDock: (side: "left" | "right" | "top") => void }) {
  const drag = useEdgeDockDrag(onDock);
  return (
    <div
      data-testid="header"
      data-hint={drag.edgeHint ?? ""}
      onPointerDown={drag.onPointerDown}
      onPointerUp={drag.onPointerUp}
      onPointerCancel={drag.onPointerCancel}
      onLostPointerCapture={drag.onLostPointerCapture}
    />
  );
}

describe("useEdgeDockDrag", () => {
  let cursor = { x: 600, y: 310 };
  let frames: FrameRequestCallback[] = [];
  const runFrames = async (count = 3) => {
    for (let i = 0; i < count; i++) {
      const run = frames;
      frames = [];
      await act(async () => {
        run.forEach((cb) => cb(0));
        await Promise.resolve();
        await Promise.resolve();
      });
    }
  };

  beforeEach(() => {
    cursor = { x: 600, y: 310 };
    frames = [];
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => {
      frames.push(cb);
      return frames.length;
    });
    vi.spyOn(stashApi, "getCursorPosition").mockImplementation(async () => ({ ...cursor }));
    vi.spyOn(stashApi, "getWindowPhysicalPosition").mockResolvedValue({ x: 500, y: 300 });
    vi.spyOn(stashApi, "getMonitorRects").mockResolvedValue([
      { x: 0, y: 0, width: 1920, height: 1080 },
    ]);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("follows the cursor and docks when released against an outer edge", async () => {
    const setPos = vi.spyOn(stashApi, "setWindowPhysicalPosition").mockResolvedValue(undefined);
    const onDock = vi.fn();
    render(<Harness onDock={onDock} />);
    const header = screen.getByTestId("header");

    fireEvent.pointerDown(header, { button: 0, pointerId: 1 });
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    cursor = { x: 1919, y: 400 };
    await runFrames();
    expect(setPos).toHaveBeenLastCalledWith(1819, 390);
    expect(header.dataset.hint).toBe("right");

    fireEvent.pointerUp(header, { pointerId: 1 });
    await waitFor(() => expect(onDock).toHaveBeenCalledWith("right"));
    expect(header.dataset.hint).toBe("");
  });

  it("does not dock on a plain click near the edge without dragging", async () => {
    cursor = { x: 1918, y: 400 };
    const setPos = vi.spyOn(stashApi, "setWindowPhysicalPosition").mockResolvedValue(undefined);
    const onDock = vi.fn();
    render(<Harness onDock={onDock} />);
    const header = screen.getByTestId("header");

    fireEvent.pointerDown(header, { button: 0, pointerId: 1 });
    await runFrames();
    fireEvent.pointerUp(header, { pointerId: 1 });
    await act(async () => {
      await Promise.resolve();
    });

    expect(setPos).not.toHaveBeenCalled();
    expect(onDock).not.toHaveBeenCalled();
  });

  it("stops following the cursor when pointer capture is lost or the window loses focus", async () => {
    const setPos = vi.spyOn(stashApi, "setWindowPhysicalPosition").mockResolvedValue(undefined);
    const onDock = vi.fn();
    render(<Harness onDock={onDock} />);
    const header = screen.getByTestId("header");

    for (const end of [
      () => fireEvent.lostPointerCapture(header, { pointerId: 1 }),
      () => fireEvent(window, new Event("blur")),
    ]) {
      cursor = { x: 600, y: 310 };
      fireEvent.pointerDown(header, { button: 0, pointerId: 1 });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });
      cursor = { x: 1919, y: 400 };
      await runFrames();
      expect(header.dataset.hint).toBe("right");

      end();
      await act(async () => {
        await Promise.resolve();
      });
      expect(header.dataset.hint).toBe("");
      setPos.mockClear();
      cursor = { x: 900, y: 500 };
      await runFrames();
      expect(setPos).not.toHaveBeenCalled();
    }
    expect(onDock).not.toHaveBeenCalled();
  });

  it("scales drag start distance by devicePixelRatio on Retina displays", async () => {
    const dprSpy = vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    const setPos = vi.spyOn(stashApi, "setWindowPhysicalPosition").mockResolvedValue(undefined);
    const onDock = vi.fn();
    try {
      render(<Harness onDock={onDock} />);
      const header = screen.getByTestId("header");

      fireEvent.pointerDown(header, { button: 0, pointerId: 1 });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });

      // 5 physical px is < 4 * 2 = 8 physical px on 2x Retina -> should not start dragging
      cursor = { x: 605, y: 310 };
      await runFrames();
      expect(setPos).not.toHaveBeenCalled();

      // 10 physical px >= 8 -> begins dragging
      cursor = { x: 610, y: 310 };
      await runFrames();
      expect(setPos).toHaveBeenCalled();
    } finally {
      dprSpy.mockRestore();
    }
  });

  it("uses logical points directly on macOS without multiplying DRAG_START_DISTANCE by DPR and supports mixed-DPI seams", async () => {
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    const dprSpy = vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    const primaryScaleSpy = vi.spyOn(stashApi, "getPrimaryMonitorScale").mockResolvedValue(2);
    const cursorSpy = vi.spyOn(stashApi, "getCursorPosition");
    const setPos = vi.spyOn(stashApi, "setWindowPhysicalPosition").mockResolvedValue(undefined);
    const onDock = vi.fn();
    // 2x Retina primary (logical 1512x982 with 37pt menu bar) + 1x external (logical 1920x1080)
    vi.spyOn(stashApi, "getMonitorRects").mockResolvedValue([
      {
        x: 0,
        y: 0,
        width: 1512,
        height: 982,
        workArea: { x: 0, y: 37, width: 1512, height: 905 },
        scaleFactor: 1,
      },
      {
        x: 1512,
        y: 0,
        width: 1920,
        height: 1080,
        workArea: { x: 1512, y: 0, width: 1920, height: 1080 },
        scaleFactor: 1,
      },
    ]);
    try {
      render(<Harness onDock={onDock} />);
      const header = screen.getByTestId("header");

      fireEvent.pointerDown(header, { button: 0, pointerId: 1 });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });

      // Primary monitor scale is queried once on pointerDown
      expect(primaryScaleSpy).toHaveBeenCalledTimes(1);
      cursorSpy.mockClear();

      // 5 logical points >= 4pt (even at DPR=2, because macOS coordinates are already logical)
      cursor = { x: 605, y: 310 };
      await runFrames();
      expect(setPos).toHaveBeenLastCalledWith(505, 300);
      // Every rAF tick receives the cached primaryScale (2)
      expect(cursorSpy).toHaveBeenCalled();
      for (const call of cursorSpy.mock.calls) {
        expect(call).toEqual([2]);
      }

      // Crossing the seam between 2x primary and 1x external produces no false dock hint
      cursor = { x: 1511, y: 310 };
      await runFrames();
      expect(header.dataset.hint).toBe("");

      // Pushing into macOS menu bar on primary triggers top-edge dock hint & docks on release
      cursor = { x: 700, y: 12 };
      await runFrames();
      expect(header.dataset.hint).toBe("top");

      fireEvent.pointerUp(header, { pointerId: 1 });
      await waitFor(() => expect(onDock).toHaveBeenCalledWith("top"));
      expect(cursorSpy).toHaveBeenLastCalledWith(2);
      expect(primaryScaleSpy).toHaveBeenCalledTimes(1);
    } finally {
      dprSpy.mockRestore();
      platformSpy.mockRestore();
    }
  });
});
