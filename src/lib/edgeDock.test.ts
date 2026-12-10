import { describe, expect, it } from "vitest";

import { detectOuterEdge } from "./edgeDock";

const primary = { x: 0, y: 0, width: 1920, height: 1080 };
const secondRight = { x: 1920, y: 0, width: 2560, height: 1440 };

describe("detectOuterEdge", () => {
  it("detects the left and right edges of a single screen", () => {
    expect(detectOuterEdge({ x: 0, y: 500 }, [primary])).toBe("left");
    expect(detectOuterEdge({ x: 4, y: 500 }, [primary])).toBe("left");
    expect(detectOuterEdge({ x: 1919, y: 500 }, [primary])).toBe("right");
    expect(detectOuterEdge({ x: 960, y: 500 }, [primary])).toBeNull();
    expect(detectOuterEdge({ x: 40, y: 500 }, [primary])).toBeNull();
  });

  it("ignores the seam between two monitors but keeps their outer edges", () => {
    const monitors = [primary, secondRight];
    expect(detectOuterEdge({ x: 1919, y: 500 }, monitors)).toBeNull();
    expect(detectOuterEdge({ x: 1920, y: 500 }, monitors)).toBeNull();
    expect(detectOuterEdge({ x: 0, y: 500 }, monitors)).toBe("left");
    expect(detectOuterEdge({ x: 4479, y: 500 }, monitors)).toBe("right");
  });

  it("detects the top edge, picks the nearest edge in a corner, and skips a top seam", () => {
    expect(detectOuterEdge({ x: 900, y: 0 }, [primary])).toBe("top");
    expect(detectOuterEdge({ x: 900, y: 6 }, [primary])).toBe("top");
    expect(detectOuterEdge({ x: 900, y: 7 }, [primary])).toBeNull();
    // Corner: 1 px from the left, 4 px from the top
    expect(detectOuterEdge({ x: 1, y: 4 }, [primary])).toBe("left");
    expect(detectOuterEdge({ x: 5, y: 0 }, [primary])).toBe("top");
    // A monitor stacked above the primary: its bottom/our top is a seam
    const above = { x: 0, y: -1080, width: 1920, height: 1080 };
    expect(detectOuterEdge({ x: 900, y: 0 }, [primary, above])).toBeNull();
    expect(detectOuterEdge({ x: 900, y: -1080 }, [primary, above])).toBe("top");
  });

  it("returns null when the pointer is outside every monitor", () => {
    expect(detectOuterEdge({ x: -50, y: 500 }, [primary])).toBeNull();
  });

  it("scales the edge dock threshold for 2x Retina monitors", () => {
    const retina = { x: 0, y: 0, width: 3024, height: 1964, scaleFactor: 2 };
    // 6 logical points * 2x = 12 physical pixels
    expect(detectOuterEdge({ x: 10, y: 500 }, [retina])).toBe("left");
    expect(detectOuterEdge({ x: 12, y: 500 }, [retina])).toBe("left");
    expect(detectOuterEdge({ x: 13, y: 500 }, [retina])).toBeNull();
    expect(detectOuterEdge({ x: 3011, y: 500 }, [retina])).toBe("right");
    expect(detectOuterEdge({ x: 3010, y: 500 }, [retina])).toBeNull();
    expect(detectOuterEdge({ x: 1500, y: 12 }, [retina])).toBe("top");
    expect(detectOuterEdge({ x: 1500, y: 13 }, [retina])).toBeNull();
  });

  it("docks to top edge when cursor enters macOS menu bar (cursor.y < workArea.y) inside full bounds", () => {
    const macPrimary = {
      x: 0,
      y: 0,
      width: 1512,
      height: 982,
      workArea: { x: 0, y: 37, width: 1512, height: 905 },
      scaleFactor: 1,
    };
    // Inside the menu bar (y = 10 < workArea.y = 37): still owns the monitor and docks top
    expect(detectOuterEdge({ x: 700, y: 10 }, [macPrimary])).toBe("top");
    // Just below the menu bar within threshold (37 + 6 = 43)
    expect(detectOuterEdge({ x: 700, y: 43 }, [macPrimary])).toBe("top");
    // Outside threshold below menu bar
    expect(detectOuterEdge({ x: 700, y: 44 }, [macPrimary])).toBeNull();
  });

  it("never triggers false top dock across stacked monitors with taskbars or menu bars", () => {
    const upper = {
      x: 0,
      y: -1080,
      width: 1920,
      height: 1080,
      workArea: { x: 0, y: -1080, width: 1920, height: 1040 }, // 40px taskbar at bottom
      scaleFactor: 1,
    };
    const lower = {
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      workArea: { x: 0, y: 37, width: 1920, height: 1003 }, // 37px menu bar at top
      scaleFactor: 1,
    };
    // Full bounds meet at y = 0, so the seam between upper and lower must NOT dock top
    expect(detectOuterEdge({ x: 900, y: 0 }, [lower, upper])).toBeNull();
    expect(detectOuterEdge({ x: 900, y: 20 }, [lower, upper])).toBeNull();
    expect(detectOuterEdge({ x: 900, y: 37 }, [lower, upper])).toBeNull();
    // Outer top edge of upper monitor still docks top
    expect(detectOuterEdge({ x: 900, y: -1078 }, [lower, upper])).toBe("top");
  });

  it("tolerates 1px fractional scaling rounding at multi-monitor seams", () => {
    const leftMon = { x: 0, y: 0, width: 1512, height: 982, scaleFactor: 1 };
    const rightMon = { x: 1513, y: 0, width: 1920, height: 1080, scaleFactor: 1 };
    expect(detectOuterEdge({ x: 1511, y: 400 }, [leftMon, rightMon])).toBeNull();
    expect(detectOuterEdge({ x: 1513, y: 400 }, [leftMon, rightMon])).toBeNull();
    expect(detectOuterEdge({ x: 0, y: 400 }, [leftMon, rightMon])).toBe("left");
    expect(detectOuterEdge({ x: 3432, y: 400 }, [leftMon, rightMon])).toBe("right");
  });

  it("prefers left/right over top in macOS menu-bar corners when closer to the full outer edge", () => {
    const macPrimary = {
      x: 0,
      y: 0,
      width: 1512,
      height: 982,
      workArea: { x: 0, y: 37, width: 1512, height: 905 },
      scaleFactor: 1,
    };
    // Top-left menu-bar corner: fullLeft=0 vs fullTop=30 -> left wins
    expect(detectOuterEdge({ x: 0, y: 30 }, [macPrimary])).toBe("left");
    // Top-right menu-bar corner: fullRight=0 vs fullTop=30 -> right wins
    expect(detectOuterEdge({ x: 1511, y: 30 }, [macPrimary])).toBe("right");
    // Away from side edges inside menu bar -> still docks top
    expect(detectOuterEdge({ x: 500, y: 20 }, [macPrimary])).toBe("top");
  });
});
