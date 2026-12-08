import { describe, expect, it } from "vitest";

import { getTheme, NOTE_THEMES, THEME_LIST } from "./themes";

describe("themes", () => {
  it("defines 8 curated themes with complete color tokens", () => {
    expect(THEME_LIST).toHaveLength(8);
    for (const theme of THEME_LIST) {
      expect(NOTE_THEMES[theme.id]).toBe(theme);
      expect(theme.surfaceRgb).toMatch(/^\d+,\s*\d+,\s*\d+$/);
      expect(theme.headerRgb).toMatch(/^\d+,\s*\d+,\s*\d+$/);
      expect(theme.accent).toMatch(/^#[0-9A-Fa-f]{6}$/);
      expect(theme.swatch).toMatch(/^#[0-9A-Fa-f]{6}$/);
      expect(theme.text).toBeTruthy();
      expect(theme.muted).toBeTruthy();
      expect(theme.popoverBg).toBeTruthy();
    }
  });

  it("includes both light and dark themes", () => {
    const darkCount = THEME_LIST.filter((t) => t.isDark).length;
    const lightCount = THEME_LIST.filter((t) => !t.isDark).length;
    expect(darkCount).toBeGreaterThanOrEqual(2);
    expect(lightCount).toBeGreaterThanOrEqual(4);
  });

  it("returns matching theme and falls back safely to graphite on unknown id", () => {
    expect(getTheme("amber").id).toBe("amber");
    expect(getTheme("midnight").isDark).toBe(true);
    expect(getTheme("non-existent-color").id).toBe("graphite");
  });
});
