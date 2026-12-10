import { afterEach, describe, expect, it, vi } from "vitest";

import {
  collapseShortcutLabel,
  formatShortcut,
  globalClipboardShortcutLabel,
  globalNewNoteShortcutLabel,
  isMacOS,
  isPrimaryModifier,
  isSecondaryClick,
  primaryShortcut,
} from "./platform";

describe("platform utilities", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    // Clean up any mocked userAgentData property if defined
    if ("userAgentData" in navigator) {
      delete (navigator as unknown as Record<string, unknown>).userAgentData;
    }
  });

  describe("isMacOS", () => {
    it("defaults to false in jsdom (non-macOS)", () => {
      expect(isMacOS()).toBe(false);
    });

    it("detects macOS via navigator.platform", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
      expect(isMacOS()).toBe(true);

      vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
      expect(isMacOS()).toBe(false);

      vi.spyOn(navigator, "platform", "get").mockReturnValue("Linux x86_64");
      expect(isMacOS()).toBe(false);
    });

    it("prefers navigator.userAgentData.platform when present", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
      Object.defineProperty(navigator, "userAgentData", {
        value: { platform: "macOS" },
        configurable: true,
      });
      expect(isMacOS()).toBe(true);

      Object.defineProperty(navigator, "userAgentData", {
        value: { platform: "Windows" },
        configurable: true,
      });
      expect(isMacOS()).toBe(false);
    });

    it("falls back to navigator.userAgent when platform is empty", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("");
      vi.spyOn(navigator, "userAgent", "get").mockReturnValue(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15"
      );
      expect(isMacOS()).toBe(true);
    });
  });

  describe("isPrimaryModifier", () => {
    it("uses Ctrl (without Meta) on Windows/Linux", () => {
      expect(isPrimaryModifier({ ctrlKey: true, metaKey: false })).toBe(true);
      expect(isPrimaryModifier({ ctrlKey: false, metaKey: true })).toBe(false);
      expect(isPrimaryModifier({ ctrlKey: true, metaKey: true })).toBe(false);
      expect(isPrimaryModifier({ ctrlKey: false, metaKey: false })).toBe(false);
    });

    it("uses Cmd/Meta (without Ctrl) on macOS", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
      expect(isPrimaryModifier({ ctrlKey: false, metaKey: true })).toBe(true);
      expect(isPrimaryModifier({ ctrlKey: true, metaKey: false })).toBe(false);
      expect(isPrimaryModifier({ ctrlKey: true, metaKey: true })).toBe(false);
      expect(isPrimaryModifier({ ctrlKey: false, metaKey: false })).toBe(false);
    });
  });

  describe("isSecondaryClick", () => {
    it("treats only non-left buttons as secondary on Windows/Linux", () => {
      expect(isSecondaryClick({ button: 0, ctrlKey: false })).toBe(false);
      expect(isSecondaryClick({ button: 0, ctrlKey: true })).toBe(false);
      expect(isSecondaryClick({ button: 2, ctrlKey: false })).toBe(true);
      expect(isSecondaryClick({ button: 1, ctrlKey: false })).toBe(true);
    });

    it("treats Ctrl+Left-Click as secondary on macOS", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
      expect(isSecondaryClick({ button: 0, ctrlKey: false })).toBe(false);
      expect(isSecondaryClick({ button: 0, ctrlKey: true })).toBe(true);
      expect(isSecondaryClick({ button: 2, ctrlKey: false })).toBe(true);
    });
  });

  describe("shortcut labels", () => {
    it("formats Windows/Linux shortcut labels by default", () => {
      expect(primaryShortcut("K")).toBe("Ctrl+K");
      expect(collapseShortcutLabel()).toBe("Ctrl+M");
      expect(globalNewNoteShortcutLabel()).toBe("Ctrl+Shift+N");
      expect(globalClipboardShortcutLabel()).toBe("Alt+Shift+V");
      expect(formatShortcut("Ctrl+K")).toBe("Ctrl+K");
      expect(formatShortcut("Ctrl+Shift+M")).toBe("Ctrl+Shift+M");
      expect(formatShortcut("Ctrl+Shift+N")).toBe("Ctrl+Shift+N");
      expect(formatShortcut("Alt+Shift+V")).toBe("Alt+Shift+V");
    });

    it("formats macOS shortcut labels consistent with Rust shortcuts.rs", () => {
      vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
      expect(primaryShortcut("K")).toBe("⌘K");
      expect(collapseShortcutLabel()).toBe("⌘⇧M");
      expect(globalNewNoteShortcutLabel()).toBe("⌃⌥N");
      expect(globalClipboardShortcutLabel()).toBe("⌃⌥V");
      expect(formatShortcut("Ctrl+K")).toBe("⌘K");
      expect(formatShortcut("Ctrl+M")).toBe("⌘⇧M");
      expect(formatShortcut("Ctrl + M")).toBe("⌘⇧M");
      expect(formatShortcut("Ctrl+Shift+M")).toBe("⌘⇧M");
      expect(formatShortcut("Ctrl+Shift+N")).toBe("⌃⌥N");
      expect(formatShortcut("Ctrl + Shift + N")).toBe("⌃⌥N");
      expect(formatShortcut("Alt+Shift+V")).toBe("⌃⌥V");
      expect(formatShortcut("Alt + Shift + V")).toBe("⌃⌥V");
      expect(formatShortcut("Ctrl++")).toBe("⌘+");
      expect(formatShortcut("Ctrl + +")).toBe("⌘+");
      expect(formatShortcut("Ctrl+Shift++")).toBe("⌘⇧+");
      expect(formatShortcut("Ctrl+-")).toBe("⌘-");
    });
  });
});
