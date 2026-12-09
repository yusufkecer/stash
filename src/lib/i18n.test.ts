import { describe, expect, it } from "vitest";

import { foldForMatch, getMessages, getThemeLabel, THEME_NAMES } from "./i18n";
import { THEME_LIST } from "./themes";

describe("i18n", () => {
  const tr = getMessages("tr") as unknown as Record<string, unknown>;
  const en = getMessages("en") as unknown as Record<string, unknown>;

  it("has every message in both languages, none of them empty", () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(tr).sort());
    for (const [locale, messages] of [["tr", tr], ["en", en]] as const) {
      for (const [key, value] of Object.entries(messages)) {
        if (typeof value === "string") {
          expect(value.trim(), `${locale}.${key}`).not.toBe("");
        } else {
          expect(typeof value, `${locale}.${key}`).toBe("function");
        }
      }
    }
  });

  it("names the 5-page limit where it mentions one", () => {
    for (const messages of [tr, en]) {
      for (const value of Object.values(messages)) {
        if (typeof value !== "string") continue;
        expect(value).not.toMatch(/(fazla|max)\s*3\b/i);
      }
    }
    expect(tr.maxPagesReached).toContain("5");
    expect(en.maxPagesReached).toContain("5");
  });

  it("has the hiding texts in both languages", () => {
    expect([tr.obscureNote, tr.revealContent, tr.obscuredPreview]).toEqual([
      "İçeriği gizle",
      "Göster",
      "Gizli not",
    ]);
    expect([en.obscureNote, en.revealContent, en.obscuredPreview]).toEqual([
      "Hide content",
      "Show",
      "Hidden note",
    ]);
  });

  it("falls back to Turkish for an unknown locale", () => {
    expect(getMessages("xx" as never)).toBe(getMessages("tr"));
  });

  it("names every theme in both languages", () => {
    for (const theme of THEME_LIST) {
      expect(THEME_NAMES.tr[theme.id]).toBeTruthy();
      expect(getThemeLabel(theme.id, "en")).toBe(THEME_NAMES.en[theme.id]);
    }
  });

  it("folds Turkish and English dotted and dotless i alike for matching", () => {
    expect(foldForMatch("İSTANBUL")).toBe(foldForMatch("istanbul"));
    expect(foldForMatch("IŞIK")).toBe(foldForMatch("ışık"));
    expect(foldForMatch("IDEAS")).toBe("ideas");
  });
});
