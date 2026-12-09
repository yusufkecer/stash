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
});
