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

  it("returns null when the pointer is outside every monitor", () => {
    expect(detectOuterEdge({ x: -50, y: 500 }, [primary])).toBeNull();
  });
});
