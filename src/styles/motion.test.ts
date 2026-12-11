import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve(__dirname, "globals.css"), "utf8");

describe("note window animations", () => {
  it("never ease past their end: a note growing past its window has its edges cut off", () => {
    // cubic-bezier(x1, y1, x2, y2) overshoots when y1 or y2 is above 1
    const overshooting = [...css.matchAll(/cubic-bezier\(([^)]*)\)/g)].filter((m) =>
      m[1]
        .split(",")
        .map(Number)
        .filter((_, i) => i % 2 === 1)
        .some((y) => y > 1)
    );
    expect(overshooting.map((m) => m[0])).toEqual([]);
  });

  it("leaves docking and detaching a free note to Windows: no motion inside its window", () => {
    // Moving or fading the note inside its window left the window's shadow, glass or
    // corners behind (an empty shadow outline, a grey box, pale corner dots)
    expect(css).not.toMatch(/\.undock-|\.dock-away-|@keyframes (undock|dock-away)/);
  });

  it("gives an edge tab no motion of its own when it appears", () => {
    // A sliding tab's first frame was filled with a pale box where it had not slid in yet
    expect(css).not.toMatch(/\.rail-tab-in-|@keyframes rail-tab-in/);
  });

  it("leaves collapsing and expanding a free note to Windows: no motion inside its window", () => {
    // Folding the note inside its window left the window's shadow outlining the empty rest
    // of it, and switching the shadow off for the fold made the window jump
    expect(css).not.toMatch(/\.note-(fold|unfold|folded)\b|\.pill-replica|@keyframes note-/);
  });
});
