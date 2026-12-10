interface NavigatorUAData {
  platform?: string;
}

/**
 * Returns true when running on macOS.
 * Evaluates dynamically so unit tests can mock `navigator.platform` / `navigator.userAgent`
 * / `navigator.userAgentData` without resetting module state.
 */
export function isMacOS(): boolean {
  if (typeof navigator === "undefined") return false;
  const uaDataPlatform = (
    navigator as Navigator & { userAgentData?: NavigatorUAData }
  ).userAgentData?.platform;
  if (uaDataPlatform) {
    return /mac/i.test(uaDataPlatform);
  }
  if (navigator.platform) {
    return /mac/i.test(navigator.platform);
  }
  return /macintosh|mac os x/i.test(navigator.userAgent ?? "");
}

/**
 * Matches the platform's primary command modifier:
 * - macOS: Cmd (`metaKey && !ctrlKey`)
 * - Windows/Linux: Ctrl (`ctrlKey && !metaKey`)
 */
export function isPrimaryModifier(e: {
  ctrlKey: boolean;
  metaKey: boolean;
}): boolean {
  return isMacOS() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
}

/**
 * Treats non-primary mouse buttons AND macOS `Ctrl+Click` (context menu trigger)
 * as secondary clicks so they never start primary window drags, resizes, or note opens.
 */
export function isSecondaryClick(e: {
  button: number;
  ctrlKey: boolean;
}): boolean {
  return e.button !== 0 || (isMacOS() && e.ctrlKey);
}

/** Formats an in-app primary-modifier shortcut such as `⌘K` (macOS) or `Ctrl+K` (Win/Linux). */
export function primaryShortcut(key: string): string {
  return isMacOS() ? `⌘${key}` : `Ctrl+${key}`;
}

/** In-app note collapse shortcut label (consistent with Rust backend / macOS Cmd+M minimize conflict). */
export function collapseShortcutLabel(): string {
  return isMacOS() ? "⌘⇧M" : "Ctrl+M";
}

/** Global "New Note" shortcut label (matches Rust `shortcuts.rs`). */
export function globalNewNoteShortcutLabel(): string {
  return isMacOS() ? "⌃⌥N" : "Ctrl+Shift+N";
}

/** Global "Quick Clipboard Note" shortcut label (matches Rust `shortcuts.rs`). */
export function globalClipboardShortcutLabel(): string {
  return isMacOS() ? "⌃⌥V" : "Alt+Shift+V";
}

const MAC_SPECIAL_SHORTCUTS: Record<string, string> = {
  "ctrl+shift+n": "⌃⌥N",
  "alt+shift+v": "⌃⌥V",
  "ctrl+m": "⌘⇧M",
};

const MAC_MODIFIER_SYMBOLS: Record<string, string> = {
  ctrl: "⌘",
  cmd: "⌘",
  mod: "⌘",
  meta: "⌘",
  control: "⌃",
  shift: "⇧",
  alt: "⌥",
  option: "⌥",
};

/**
 * Formats a Windows/Linux-style shortcut descriptor (e.g. `"Ctrl+K"`, `"Ctrl+Shift+M"`,
 * `"Ctrl+Shift+N"`, `"Alt+Shift+V"`) for the active OS. Returns the input unchanged on
 * Windows/Linux.
 */
export function formatShortcut(shortcut: string): string {
  if (!isMacOS()) return shortcut;
  const compact = shortcut.replace(/\s+/g, "");
  const special = MAC_SPECIAL_SHORTCUTS[compact.toLowerCase()];
  if (special) return special;

  // Preserve a trailing literal "+" key (e.g. "Ctrl++" or "Ctrl + +").
  const endsWithPlusKey = compact === "+" || compact.endsWith("++");
  const body = endsWithPlusKey ? compact.slice(0, -1) : compact;
  const parts = body
    .split("+")
    .filter((part) => part.length > 0)
    .map((part) => MAC_MODIFIER_SYMBOLS[part.toLowerCase()] ?? part);
  if (endsWithPlusKey) {
    parts.push("+");
  }
  return parts.join("");
}
