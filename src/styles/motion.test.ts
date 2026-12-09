import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve(__dirname, "globals.css"), "utf8");

function ruleFor(selector: string): string {
  const start = css.indexOf(`${selector} {`);
  expect(start, `${selector} is missing`).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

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

  it("slides an edge tab out of its edge, without overshoot", () => {
    for (const side of ["right", "left", "top"]) {
      expect(ruleFor(`.rail-tab-in-${side}`)).toContain("cubic-bezier(0.16, 1, 0.3, 1)");
    }
    expect(css).toContain(".rail-tab-in-right, .rail-tab-in-left, .rail-tab-in-top,");
  });

  it("cross-fades the note's title bar with the pill copy while folding and unfolding", () => {
    // The layer coming eases out and the one going eases in, so together they never dip
    // (the header would blink pale halfway through)
    expect(ruleFor(".note-fold > .pill-replica")).toContain("pill-in 190ms ease-out");
    expect(ruleFor(".note-fold > :first-child")).toContain("pill-out 190ms ease-in");
    expect(ruleFor(".note-folded > :first-child")).toContain("opacity: 0");
    expect(ruleFor(".note-unfold > .pill-replica")).toContain("pill-out 200ms ease-in");
    expect(ruleFor(".note-unfold > :first-child")).toContain("pill-in 200ms ease-out");
    // Its corner matches the pill's 8px rounding
    expect(ruleFor(".pill-replica")).toContain("border-bottom-right-radius: 8px");
  });

  it("with reduced motion, the fold neither animates nor hides the title bar", () => {
    const reduced = css.slice(css.indexOf("@media (prefers-reduced-motion: reduce)"));
    expect(reduced).toContain(".note-fold > *, .note-unfold > * { animation: none; }");
    expect(reduced).toContain(".note-folded > :first-child { opacity: 1;");
    expect(reduced).toContain(".pill-replica { display: none; }");
  });
});
