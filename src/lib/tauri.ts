import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  availableMonitors,
  cursorPosition,
  getCurrentWindow,
  PhysicalPosition,
} from "@tauri-apps/api/window";

import { countNoteChecklistProgress } from "./checklist";
import { buildNotePreview } from "./notePreview";

export type ResizeDirection =
  | "North"
  | "South"
  | "East"
  | "West"
  | "NorthEast"
  | "NorthWest"
  | "SouthEast"
  | "SouthWest";
import type { ScreenRect } from "./edgeDock";
import type {
  CreateNoteInput,
  DockSide,
  DroppedFileItem,
  NoteRecord,
  NoteSummary,
  NoteTabSummary,
  RailSnapshot,
} from "./types";
import { MAX_TABS_PER_NOTE } from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

// The one native context menu (see showContextMenu) and the actions its items run now
let contextMenu: { key: string; menu: import("@tauri-apps/api/menu").Menu } | null = null;
let contextMenuActions: Array<() => void> = [];

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export function toDisplayAssetUrl(filePathOrDataUrl: string): string {
  if (
    filePathOrDataUrl.startsWith("data:") ||
    filePathOrDataUrl.startsWith("http://") ||
    filePathOrDataUrl.startsWith("https://") ||
    filePathOrDataUrl.startsWith("asset:")
  ) {
    return filePathOrDataUrl;
  }
  if (!isTauriRuntime()) {
    return filePathOrDataUrl;
  }
  return convertFileSrc(filePathOrDataUrl);
}

function isSafeLocalAttachmentPath(decoded: string): boolean {
  const trimmed = decoded.trim();
  if (!trimmed) return false;
  // Note: apostrophe (') is legal in Windows usernames (e.g. C:\Users\O'Brien\...)
  // and safe here because we assign the resolved URL via DOM img.setAttribute("src", ...).
  if (/[<>"\0]/.test(trimmed)) return false;
  // Reject UNC or mixed-slash network paths (\\, //, \/, /\)
  if (/^[/\\]{2}/.test(trimmed)) return false;
  // Reject URI schemes (http:, https:, data:, javascript:, asset:, file:, etc.)
  // while permitting Windows drive prefixes like C:\ or D:/
  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed) && !/^[a-z]:[/\\]/i.test(trimmed)) {
    return false;
  }
  return true;
}

/**
 * Safely converts `<img src="stash-local://<encoded-path>">` attributes written by
 * Rust clipboard capture into displayable asset URLs. Uses DOMParser so literal
 * text/code mentioning `stash-local://` is never touched and raw HTML cannot be injected.
 */
export function hydrateLocalAssets(html: string): string {
  if (!html || !html.includes("stash-local://")) return html;
  try {
    const parser = new DOMParser();
    const doc = parser.parseFromString(html, "text/html");
    let changed = false;
    doc.querySelectorAll('img[src^="stash-local://"]').forEach((img) => {
      const rawSrc = img.getAttribute("src") ?? "";
      const encoded = rawSrc.slice("stash-local://".length);
      let decoded = "";
      try {
        decoded = decodeURIComponent(encoded);
      } catch {
        img.removeAttribute("src");
        changed = true;
        return;
      }
      if (!isSafeLocalAttachmentPath(decoded)) {
        img.removeAttribute("src");
        changed = true;
        return;
      }
      const resolved = isTauriRuntime() ? convertFileSrc(decoded) : decoded;
      img.setAttribute("src", resolved);
      changed = true;
    });
    return changed ? doc.body.innerHTML : html;
  } catch {
    return html;
  }
}

export function normalizeTagClient(
  raw: string,
  locale: "tr" | "en" = "tr"
): string {
  const stripped = raw.trim().replace(/^#+/, "").trim();
  return locale === "en"
    ? stripped.replace(/İ/g, "i").toLowerCase()
    : stripped.toLocaleLowerCase("tr-TR");
}

export function normalizeTagListClient(
  rawList: string[],
  locale: "tr" | "en" = "tr"
): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of rawList) {
    const norm = normalizeTagClient(item, locale);
    const foldKey = norm.replace(/[İIı]/g, "i").toLowerCase();
    if (!norm || Array.from(norm).length > 28 || seen.has(foldKey)) continue;
    seen.add(foldKey);
    out.push(norm);
    if (out.length >= 10) break;
  }
  return out;
}

/* -------------------------------------------------------------------------- */
/*  Browser Preview Fallback (for `npm run dev` preview without Rust binary)  */
/* -------------------------------------------------------------------------- */

const MOCK_KEY = "stash_phase2_mock_notes_v1";
const MOCK_AUTOSTART_KEY = "stash_phase2_mock_autostart";
const MOCK_HUB_THEME_KEY = "stash_phase2_mock_hub_theme";
const MOCK_LOCALE_KEY = "stash_phase2_mock_locale";
const mockLocaleListeners = new Set<(locale: "tr" | "en") => void>();

function loadMockNotes(): NoteRecord[] {
  try {
    const raw = localStorage.getItem(MOCK_KEY);
    if (raw) return JSON.parse(raw) as NoteRecord[];
  } catch {
    // ignore
  }
  const now = new Date().toISOString();
  const seed: NoteRecord[] = [
    {
      id: "welcome-preview",
      title: "Stash'e Hoş Geldin",
      color: "amber",
      tags: ["rehber"],
      is_archived: false,
      deleted_at: null,
      reminder_at: null,
      reminder_notified: false,
      active_tab_id: "tab-1",
      tabs: [
        {
          id: "tab-1",
          note_id: "welcome-preview",
          title: "Başlangıç",
          content:
            "<p>Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır.</p>" +
            '<ul data-type="taskList">' +
            '<li data-type="taskItem" data-checked="true"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Üst kısma gelerek araç çubuğunu aç</p></div></li>' +
            '<li data-type="taskItem" data-checked="false"><label><input type="checkbox"><span></span></label><div><p><strong>Ctrl + V</strong> ile ekran görüntüsü veya kod yapıştır</p></div></li>' +
            '<li data-type="taskItem" data-checked="false"><label><input type="checkbox"><span></span></label><div><p>Bir dosya veya klasörü sürükleyip bırak</p></div></li>' +
            "</ul>",
          plain_text:
            "Masaüstünde hafif, cam efektli ve tamamen yerel yapışkan notların hazır.",
          position: 0,
          updated_at: now,
        },
        {
          id: "tab-2",
          note_id: "welcome-preview",
          title: "Kısayollar",
          content:
            "<p>Tek not içinde <strong>5 sekmeye kadar</strong> sayfa tutabilirsin.</p>" +
            '<pre><code class="language-typescript">Ctrl + N // Yeni not\nCtrl + L // Kilitle\nCtrl + M // Daralt</code></pre>',
          plain_text: "Tek not içinde 5 sekmeye kadar sayfa tutabilirsin.",
          position: 1,
          updated_at: now,
        },
      ],
      created_at: now,
      updated_at: now,
      window: {
        x: 120,
        y: 100,
        width: 360,
        height: 400,
        is_pinned: false,
        is_open: true,
        is_collapsed: false,
        is_locked: false,
        dock_side: null,
        opacity: 0.94,
        font_scale: 1.0,
      },
    },
  ];
  saveMockNotes(seed);
  return seed;
}

function saveMockNotes(notes: NoteRecord[]): void {
  try {
    localStorage.setItem(MOCK_KEY, JSON.stringify(notes));
  } catch {
    // ignore
  }
}

function updateMockNote(
  id: string,
  updater: (note: NoteRecord) => NoteRecord
): NoteRecord {
  const list = loadMockNotes();
  const idx = list.findIndex((n) => n.id === id);
  if (idx === -1) throw new Error("Note not found");
  const next = updater(list[idx]);
  list[idx] = next;
  saveMockNotes(list);
  return next;
}

/* -------------------------------------------------------------------------- */
/*  Typed Stash Backend API                                                   */
/* -------------------------------------------------------------------------- */

/**
 * Tab summaries for the Hub. Like `list_note_summaries` in Rust, only the tab a card shows
 * gets a preview: the active one, or the first with text when that one is empty.
 */
function summaryTabs(note: NoteRecord): NoteTabSummary[] {
  let previewed = false;
  return note.tabs.map((tab) => {
    const wantsPreview =
      tab.id === note.active_tab_id || (!previewed && tab.plain_text.trim() !== "");
    const preview = wantsPreview ? buildNotePreview(tab.content) : [];
    if (preview.length > 0) previewed = true;
    return { id: tab.id, title: tab.title, plain_text: tab.plain_text, preview };
  });
}

export interface SyncSummary {
  pushed: number;
  pulled: number;
  removed_here: number;
  conflicts: number;
  deferred: number;
  skipped_large: string[];
  /** Notes whose file in the repo is damaged (left out until it is fixed there). */
  unreadable: string[];
}

export interface SyncStatus {
  /** This build can sign in to GitHub */
  available: boolean;
  signed_in: boolean;
  account: string | null;
  repo: string | null;
  enabled: boolean;
  device_name: string;
  interval_min: number;
  running: boolean;
  last_ok: string | null;
  last_error: string | null;
  last_summary: SyncSummary | null;
}

export interface SyncLoginCode {
  user_code: string;
  verification_uri: string;
  interval: number;
  expires_in: number;
}

export interface SyncRepo {
  full_name: string;
  private: boolean;
  default_branch: string;
}

export type SyncLoginState = "pending" | "done" | "expired" | "denied";

/** A sign-in check: while pending, `interval` is how many seconds to wait before the next
 * one (GitHub raises it when asked too often). */
export interface SyncLoginPoll {
  state: SyncLoginState;
  interval: number;
}

export interface SyncSettings {
  repo?: string;
  deviceName?: string;
  intervalMin?: number;
  enabled?: boolean;
}

// Browser mock: a sign-in that is approved on the second check, one private repo
const mockSync: SyncStatus & { polls: number } = {
  available: true,
  signed_in: false,
  account: null,
  repo: null,
  enabled: false,
  device_name: "Bu bilgisayar",
  interval_min: 5,
  running: false,
  last_ok: null,
  last_error: null,
  last_summary: null,
  polls: 0,
};
const mockSyncListeners = new Set<(status: SyncStatus) => void>();

function mockSyncStatus(): SyncStatus {
  const { polls: _polls, ...status } = mockSync;
  return { ...status };
}

function emitMockSync() {
  const status = mockSyncStatus();
  mockSyncListeners.forEach((listener) => listener(status));
}

export const stashApi = {
  async getNote(id: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      const notes = loadMockNotes();
      return notes.find((n) => n.id === id) ?? notes[0];
    }
    return invoke<NoteRecord>("get_note", { id });
  },

  async listNotes(): Promise<NoteRecord[]> {
    if (!isTauriRuntime()) return loadMockNotes();
    return invoke<NoteRecord[]>("list_notes");
  },

  async listNoteSummaries(): Promise<NoteSummary[]> {
    if (!isTauriRuntime()) {
      return loadMockNotes().map((n) => {
        const progress = countNoteChecklistProgress(n);
        return {
          id: n.id,
          title: n.title,
          title_color: n.title_color,
          color: n.color,
          tags: n.tags,
          is_archived: n.is_archived,
          deleted_at: n.deleted_at,
          reminder_at: n.reminder_at,
          reminder_notified: n.reminder_notified,
          active_tab_id: n.active_tab_id,
          tab_count: n.tabs.length,
          tabs: summaryTabs(n),
          checklist_done: progress.done,
          checklist_total: progress.total,
          created_at: n.created_at,
          updated_at: n.updated_at,
          window: n.window,
        };
      });
    }
    return invoke<NoteSummary[]>("list_note_summaries");
  },

  async listTags(): Promise<string[]> {
    if (!isTauriRuntime()) {
      const set = new Set<string>();
      for (const n of loadMockNotes()) {
        if (n.deleted_at) continue;
        for (const t of n.tags ?? []) set.add(t);
      }
      return Array.from(set).sort();
    }
    return invoke<string[]>("list_tags");
  },

  async createNote(input?: CreateNoteInput): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      const notes = loadMockNotes();
      const now = new Date().toISOString();
      const noteId = crypto.randomUUID();
      const tabId = crypto.randomUUID();
      const created: NoteRecord = {
        id: noteId,
        title: input?.title ?? "",
        color: input?.color ?? "graphite",
        tags: normalizeTagListClient(input?.tags ?? []),
        is_archived: false,
        deleted_at: null,
        reminder_at: null,
        reminder_notified: false,
        active_tab_id: tabId,
        tabs: [
          {
            id: tabId,
            note_id: noteId,
            title: "Sayfa 1",
            content: input?.content ?? "",
            plain_text: input?.plain_text ?? "",
            position: 0,
            updated_at: now,
          },
        ],
        created_at: now,
        updated_at: now,
        window: {
          x: 140,
          y: 120,
          width: 340,
          height: 370,
          is_pinned: false,
          is_open: true,
          is_collapsed: false,
          is_locked: false,
          dock_side: null,
          opacity: 0.93,
          font_scale: 1.0,
        },
      };
      notes.unshift(created);
      saveMockNotes(notes);
      return created;
    }
    return invoke<NoteRecord>("create_note", { input: input ?? null });
  },

  async openNote(id: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        is_archived: false,
        deleted_at: null,
        window: { ...n.window, is_open: true },
      }));
    }
    return invoke<NoteRecord>("open_note", { id });
  },

  async updateTabContent(input: {
    note_id: string;
    tab_id: string;
    note_title?: string;
    content: string;
    plain_text: string;
  }): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      const now = new Date().toISOString();
      return updateMockNote(input.note_id, (n) => {
        if (!n.tabs.some((t) => t.id === input.tab_id)) {
          throw new Error("Tab not found");
        }
        return {
          ...n,
          title: input.note_title ?? n.title,
          updated_at: now,
          tabs: n.tabs.map((t) =>
            t.id === input.tab_id
              ? {
                  ...t,
                  content: input.content,
                  plain_text: input.plain_text,
                  updated_at: now,
                }
              : t
          ),
        };
      });
    }
    return invoke<NoteRecord>("update_tab_content", { input });
  },

  /**
   * Tells the backend this note window has typing that may not be saved yet, so an AI
   * client connected through `stash.exe mcp` leaves the note alone for a moment.
   */
  async reportTyping(noteId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("note_typing", { id: noteId });
  },

  async addNoteTab(noteId: string, title?: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      const now = new Date().toISOString();
      return updateMockNote(noteId, (n) => {
        if (n.tabs.length >= MAX_TABS_PER_NOTE) return n;
        const tabId = crypto.randomUUID();
        return {
          ...n,
          active_tab_id: tabId,
          updated_at: now,
          tabs: [
            ...n.tabs,
            {
              id: tabId,
              note_id: noteId,
              title: title?.trim() || `Sayfa ${n.tabs.length + 1}`,
              content: "",
              plain_text: "",
              position: n.tabs.length,
              updated_at: now,
            },
          ],
        };
      });
    }
    return invoke<NoteRecord>("add_note_tab", {
      noteId,
      title: title ?? null,
    });
  },

  async renameNoteTab(
    noteId: string,
    tabId: string,
    title: string
  ): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(noteId, (n) => ({
        ...n,
        tabs: n.tabs.map((t) =>
          t.id === tabId ? { ...t, title: title.trim() || t.title } : t
        ),
      }));
    }
    return invoke<NoteRecord>("rename_note_tab", { noteId, tabId, title });
  },

  async deleteNoteTab(noteId: string, tabId: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(noteId, (n) => {
        if (n.tabs.length <= 1) return n;
        const remaining = n.tabs
          .filter((t) => t.id !== tabId)
          .map((t, i) => ({ ...t, position: i }));
        return {
          ...n,
          active_tab_id:
            n.active_tab_id === tabId ? remaining[0].id : n.active_tab_id,
          tabs: remaining,
        };
      });
    }
    return invoke<NoteRecord>("delete_note_tab", { noteId, tabId });
  },

  async setActiveTab(noteId: string, tabId: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(noteId, (n) => ({ ...n, active_tab_id: tabId }));
    }
    return invoke<NoteRecord>("set_active_tab", { noteId, tabId });
  },

  async updateStyle(
    id: string,
    payload: {
      color?: string;
      title_color?: string;
      clear_title_color?: boolean;
      opacity?: number;
      font_scale?: number;
    }
  ): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        color: payload.color ?? n.color,
        title_color: payload.clear_title_color
          ? null
          : payload.title_color !== undefined
            ? payload.title_color
            : n.title_color,
        updated_at: new Date().toISOString(),
        window: {
          ...n.window,
          opacity: payload.opacity ?? n.window.opacity,
          font_scale: payload.font_scale ?? n.window.font_scale,
        },
      }));
    }
    return invoke<NoteRecord>("update_note_style", {
      input: { id, ...payload },
    });
  },

  async setPinned(id: string, pinned: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, is_pinned: pinned },
      }));
    }
    return invoke<NoteRecord>("set_note_pinned", { id, pinned });
  },

  async setLocked(id: string, locked: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, is_locked: locked },
      }));
    }
    return invoke<NoteRecord>("set_note_locked", { id, locked });
  },

  /** Hides the note's content behind a blur (screen privacy), or shows it for good. */
  async setObscured(id: string, obscured: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, is_obscured: obscured },
      }));
    }
    return invoke<NoteRecord>("set_note_obscured", { id, obscured });
  },

  /** Opens a docked note out beside its edge, or tucks it back into its tab. */
  async setDockOpen(id: string, open: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("set_note_dock_open", { id, open });
  },

  async setKeepOpen(id: string, keepOpen: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, keep_open: keepOpen },
      }));
    }
    return invoke<NoteRecord>("set_note_keep_open", { id, keepOpen });
  },

  async setCollapsed(id: string, collapsed: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, is_collapsed: collapsed, dock_side: null },
      }));
    }
    return invoke<NoteRecord>("set_note_collapsed", { id, collapsed });
  },

  async setDocked(id: string, side: DockSide | null): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, dock_side: side, is_collapsed: false },
      }));
    }
    return invoke<NoteRecord>("set_note_docked", { id, side });
  },

  async closeNote(id: string): Promise<void> {
    if (!isTauriRuntime()) {
      if (loadMockNotes().find((n) => n.id === id)?.window.keep_open) return;
      updateMockNote(id, (n) => ({
        ...n,
        window: { ...n.window, is_open: false },
      }));
      return;
    }
    await invoke("close_note", { id });
  },

  async setArchived(id: string, archived: boolean): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        is_archived: archived,
        window: { ...n.window, is_open: archived ? false : n.window.is_open },
      }));
    }
    return invoke<NoteRecord>("set_note_archived", { id, archived });
  },

  async moveToTrash(id: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        deleted_at: new Date().toISOString(),
        window: { ...n.window, is_open: false },
      }));
    }
    return invoke<NoteRecord>("move_note_to_trash", { id });
  },

  async restoreFromTrash(id: string): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        deleted_at: null,
        is_archived: false,
      }));
    }
    return invoke<NoteRecord>("restore_note_from_trash", { id });
  },

  async deletePermanently(id: string): Promise<void> {
    if (!isTauriRuntime()) {
      saveMockNotes(loadMockNotes().filter((n) => n.id !== id));
      return;
    }
    await invoke("delete_note_permanently", { id });
  },

  async emptyTrash(): Promise<number> {
    if (!isTauriRuntime()) {
      const list = loadMockNotes();
      const kept = list.filter((n) => !n.deleted_at);
      saveMockNotes(kept);
      return list.length - kept.length;
    }
    return invoke<number>("empty_trash");
  },

  async setReminder(id: string, reminderAt: string | null): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      return updateMockNote(id, (n) => ({
        ...n,
        reminder_at: reminderAt,
        reminder_notified: false,
      }));
    }
    return invoke<NoteRecord>("set_note_reminder", { id, reminderAt });
  },

  async updateNoteTags(id: string, tags: string[]): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      const mockLocale =
        localStorage.getItem(MOCK_LOCALE_KEY) === "en" ? "en" : "tr";
      const cleaned = normalizeTagListClient(tags, mockLocale);
      return updateMockNote(id, (n) => ({
        ...n,
        tags: cleaned,
        updated_at: new Date().toISOString(),
      }));
    }
    return invoke<NoteRecord>("update_note_tags", { id, tags });
  },

  async getHubTheme(): Promise<string> {
    if (!isTauriRuntime()) {
      return localStorage.getItem(MOCK_HUB_THEME_KEY) || "amber";
    }
    return invoke<string>("get_hub_theme");
  },

  async setHubTheme(color: string): Promise<string> {
    if (!isTauriRuntime()) {
      localStorage.setItem(MOCK_HUB_THEME_KEY, color);
      return color;
    }
    return invoke<string>("set_hub_theme", { color });
  },

  async getAppLocale(): Promise<"tr" | "en"> {
    if (!isTauriRuntime()) {
      const saved = localStorage.getItem(MOCK_LOCALE_KEY);
      return saved === "en" ? "en" : "tr";
    }
    const res = await invoke<string>("get_app_locale");
    return res === "en" ? "en" : "tr";
  },

  async setAppLocale(locale: "tr" | "en"): Promise<"tr" | "en"> {
    if (!isTauriRuntime()) {
      localStorage.setItem(MOCK_LOCALE_KEY, locale);
      mockLocaleListeners.forEach((fn) => fn(locale));
      return locale;
    }
    const res = await invoke<string>("set_app_locale", { locale });
    return res === "en" ? "en" : "tr";
  },

  async applyBulkNoteStyle(payload: {
    opacity?: number;
    fontScale?: number;
  }): Promise<number> {
    if (!isTauriRuntime()) {
      const notes = loadMockNotes();
      let count = 0;
      const updated = notes.map((n) => {
        if (n.deleted_at || n.is_archived) return n;
        count++;
        return {
          ...n,
          window: {
            ...n.window,
            opacity:
              payload.opacity !== undefined
                ? Math.min(1, Math.max(0.45, payload.opacity))
                : n.window.opacity,
            font_scale:
              payload.fontScale !== undefined
                ? Math.min(1.75, Math.max(0.75, payload.fontScale))
                : n.window.font_scale,
          },
        };
      });
      saveMockNotes(updated);
      return count;
    }
    return invoke<number>("apply_bulk_note_style", {
      opacity: payload.opacity ?? null,
      fontScale: payload.fontScale ?? null,
    });
  },

  async dockAllNotes(side: DockSide | null): Promise<number> {
    if (!isTauriRuntime()) {
      const notes = loadMockNotes();
      let count = 0;
      const updated = notes.map((n) => {
        if (n.deleted_at || n.is_archived || !n.window.is_open) return n;
        if (side === null && n.window.dock_side === null) return n;
        count++;
        return {
          ...n,
          window: {
            ...n.window,
            dock_side: side,
            is_collapsed: false,
          },
        };
      });
      saveMockNotes(updated);
      return count;
    }
    return invoke<number>("dock_all_notes", { side });
  },

  async savePastedImage(base64Data: string, mimeType: string): Promise<string> {
    if (!isTauriRuntime()) {
      return base64Data;
    }
    const savedPath = await invoke<string>("save_pasted_image", {
      input: { base64_data: base64Data, mime_type: mimeType },
    });
    return toDisplayAssetUrl(savedPath);
  },

  async copyDroppedImage(sourcePath: string): Promise<string> {
    if (!isTauriRuntime()) {
      return toDisplayAssetUrl(sourcePath);
    }
    const copiedPath = await invoke<string>("copy_dropped_image", {
      sourcePath,
    });
    return toDisplayAssetUrl(copiedPath);
  },

  async openExternalPath(path: string, allowExecutable = false): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("open_external_path", { path, allowExecutable });
  },

  async openExternalUrl(url: string): Promise<void> {
    if (!isTauriRuntime()) {
      window.open(url, "_blank", "noopener,noreferrer");
      return;
    }
    await invoke("open_external_url", { url });
  },

  async exportNotes(format: "markdown" | "json"): Promise<string> {
    if (!isTauriRuntime()) {
      const notes = loadMockNotes().filter((n) => !n.deleted_at);
      const blob = new Blob(
        [
          format === "json"
            ? JSON.stringify(notes, null, 2)
            : notes
                .map(
                  (n) =>
                    `## ${n.title || "Başlıksız Not"}\n\n${n.tabs
                      .map((t) => t.plain_text)
                      .join("\n\n")}`
                )
                .join("\n\n---\n\n"),
        ],
        { type: "text/plain;charset=utf-8" }
      );
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `stash-export.${format === "json" ? "json" : "md"}`;
      a.click();
      URL.revokeObjectURL(url);
      return a.download;
    }
    return invoke<string>("export_notes", { format });
  },

  async importNotesJson(jsonContent: string): Promise<number> {
    if (!isTauriRuntime()) {
      const parsed = JSON.parse(jsonContent) as NoteRecord[];
      const existing = loadMockNotes();
      const map = new Map(existing.map((n) => [n.id, n]));
      let applied = 0;
      for (const note of parsed) {
        const normalizedTags = normalizeTagListClient(note.tags ?? []);
        const current = map.get(note.id);
        if (current) {
          if (Date.parse(current.updated_at) >= Date.parse(note.updated_at)) {
            continue;
          }
          map.set(note.id, {
            ...note,
            tags: normalizedTags,
            window: {
              ...current.window,
              is_open:
                note.is_archived || note.deleted_at
                  ? false
                  : current.window.is_open,
            },
          });
        } else {
          map.set(note.id, {
            ...note,
            tags: normalizedTags,
            window: { ...note.window, is_open: false },
          });
        }
        applied++;
      }
      saveMockNotes(Array.from(map.values()));
      return applied;
    }
    return invoke<number>("import_notes_json", { jsonContent });
  },

  async getAutostartEnabled(): Promise<boolean> {
    if (!isTauriRuntime()) {
      return localStorage.getItem(MOCK_AUTOSTART_KEY) === "true";
    }
    return invoke<boolean>("get_autostart_enabled");
  },

  async setAutostartEnabled(enabled: boolean): Promise<boolean> {
    if (!isTauriRuntime()) {
      localStorage.setItem(MOCK_AUTOSTART_KEY, String(enabled));
      return enabled;
    }
    return invoke<boolean>("set_autostart_enabled", { enabled });
  },

  async showAllNotes(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("show_all_notes");
  },

  async hideAllNotes(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("hide_all_notes");
  },

  async openHub(): Promise<void> {
    if (!isTauriRuntime()) {
      window.open("/hub.html", "_blank");
      return;
    }
    await invoke("open_hub");
  },

  async captureClipboardNote(): Promise<NoteRecord> {
    if (!isTauriRuntime()) {
      let text = "";
      try {
        text = await navigator.clipboard.readText();
      } catch {
        // ignore in jsdom / blocked browser context
      }
      return this.createNote({
        title: text ? text.trim().split("\n")[0].slice(0, 42) : "Pano Notu",
        content: text ? `<p>${text.replace(/</g, "&lt;")}</p>` : "",
        plain_text: text,
        tags: ["pano"],
      });
    }
    return invoke<NoteRecord>("capture_clipboard_note");
  },

  async syncGetStatus(): Promise<SyncStatus> {
    if (!isTauriRuntime()) return mockSyncStatus();
    return invoke<SyncStatus>("sync_get_status");
  },

  async syncStartLogin(): Promise<SyncLoginCode> {
    if (!isTauriRuntime()) {
      mockSync.polls = 0;
      return {
        user_code: "ABCD-1234",
        verification_uri: "https://github.com/login/device",
        interval: 1,
        expires_in: 900,
      };
    }
    return invoke<SyncLoginCode>("sync_start_login");
  },

  async syncPollLogin(): Promise<SyncLoginPoll> {
    if (!isTauriRuntime()) {
      mockSync.polls += 1;
      if (mockSync.polls < 2) return { state: "pending", interval: 1 };
      mockSync.signed_in = true;
      mockSync.account = "stash-user";
      emitMockSync();
      return { state: "done", interval: 0 };
    }
    return invoke<SyncLoginPoll>("sync_poll_login");
  },

  async syncCancelLogin(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("sync_cancel_login");
  },

  async syncListRepos(): Promise<SyncRepo[]> {
    if (!isTauriRuntime()) {
      return [
        { full_name: "stash-user/stash-notes", private: true, default_branch: "main" },
        { full_name: "stash-user/blog", private: false, default_branch: "main" },
      ];
    }
    return invoke<SyncRepo[]>("sync_list_repos");
  },

  async syncCreateRepo(name: string): Promise<SyncRepo> {
    if (!isTauriRuntime()) {
      return { full_name: `stash-user/${name}`, private: true, default_branch: "main" };
    }
    return invoke<SyncRepo>("sync_create_repo", { name });
  },

  async syncConfigure(settings: SyncSettings): Promise<SyncStatus> {
    if (!isTauriRuntime()) {
      if (settings.repo !== undefined) mockSync.repo = settings.repo;
      if (settings.deviceName !== undefined) mockSync.device_name = settings.deviceName;
      if (settings.intervalMin !== undefined) mockSync.interval_min = settings.intervalMin;
      if (settings.enabled !== undefined) mockSync.enabled = settings.enabled;
      emitMockSync();
      return mockSyncStatus();
    }
    return invoke<SyncStatus>("sync_configure", {
      repo: settings.repo ?? null,
      deviceName: settings.deviceName ?? null,
      intervalMin: settings.intervalMin ?? null,
      enabled: settings.enabled ?? null,
    });
  },

  async syncNow(): Promise<void> {
    if (!isTauriRuntime()) {
      mockSync.last_ok = new Date().toISOString();
      mockSync.last_summary = {
        pushed: 1,
        pulled: 0,
        removed_here: 0,
        conflicts: 0,
        deferred: 0,
        skipped_large: [],
        unreadable: [],
      };
      emitMockSync();
      return;
    }
    await invoke("sync_now");
  },

  async syncSignOut(): Promise<SyncStatus> {
    if (!isTauriRuntime()) {
      mockSync.signed_in = false;
      mockSync.account = null;
      mockSync.enabled = false;
      emitMockSync();
      return mockSyncStatus();
    }
    return invoke<SyncStatus>("sync_sign_out");
  },

  async onSyncStatus(handler: (status: SyncStatus) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) {
      mockSyncListeners.add(handler);
      return () => {
        mockSyncListeners.delete(handler);
      };
    }
    return listen<SyncStatus>("sync:status", (event) => handler(event.payload));
  },

  /** "Şimdi yedek al": a full backup that is kept until it is deleted by hand. Resolves to
   * its file name. */
  async createBackupNow(): Promise<string> {
    if (!isTauriRuntime()) {
      return `stash-manual-${new Date().toISOString().replace(/[-:.TZ]/g, "")}-hub.json`;
    }
    return invoke<string>("create_backup_now");
  },

  async openBackupsFolder(): Promise<string> {
    if (!isTauriRuntime()) {
      return "%APPDATA%/Stash/backups";
    }
    return invoke<string>("open_backups_folder");
  },

  /** Shows this window once its page has painted. Resolves false when the backend kept it
   * hidden (a docked note tucked away while its page was still starting). */
  async revealCurrentWindow(): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    try {
      return (await invoke<boolean>("reveal_window")) !== false;
    } catch {
      // ignore if window already closed
      return false;
    }
  },

  async startWindowDragging(): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().startDragging();
  },

  /** Resizes this window from one of its borders or corners, following the pointer. */
  async startWindowResize(direction: ResizeDirection): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().startResizeDragging(direction);
  },

  /** Cursor position in physical pixels (global desktop space). */
  async getCursorPosition(): Promise<{ x: number; y: number } | null> {
    if (!isTauriRuntime()) return null;
    const p = await cursorPosition();
    return { x: p.x, y: p.y };
  },

  /** This window's outer top-left corner in physical pixels. */
  async getWindowPhysicalPosition(): Promise<{ x: number; y: number } | null> {
    if (!isTauriRuntime()) return null;
    const p = await getCurrentWindow().outerPosition();
    return { x: p.x, y: p.y };
  },

  async setWindowPhysicalPosition(x: number, y: number): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().setPosition(new PhysicalPosition(Math.round(x), Math.round(y)));
  },

  /** Every monitor's bounds in physical pixels. */
  async getMonitorRects(): Promise<ScreenRect[]> {
    if (!isTauriRuntime()) return [];
    const monitors = await availableMonitors();
    return monitors.map((m) => ({
      x: m.position.x,
      y: m.position.y,
      width: m.size.width,
      height: m.size.height,
    }));
  },

  async closeCurrentWindow(): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().close();
  },

  async minimizeCurrentWindow(): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().minimize();
  },

  async onNoteUpdated(
    handler: (note: NoteRecord) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen<NoteRecord>("note:updated", (event) =>
      handler(event.payload)
    );
  },

  /** Fired by the backend reminder loop at the moment this note's reminder comes due. */
  /**
   * Ids of notes whose title, tags or tab text contain `query` (backend SQLite FTS5).
   * The browser mock filters its local notes the same way.
   */
  async searchNotes(query: string): Promise<string[]> {
    const fold = (s: string) => s.replace(/[İIı]/g, "i").toLowerCase();
    const q = fold(query.trim().replace(/^#+/, "").trim());
    if (!q) return [];
    if (!isTauriRuntime()) {
      return loadMockNotes()
        .filter((n) =>
          [n.title, ...(n.tags ?? []), ...n.tabs.flatMap((t) => [t.title, t.plain_text])]
            .some((field) => fold(field).includes(q))
        )
        .map((n) => n.id);
    }
    return invoke<string[]>("search_notes", { query });
  },

  /** Edge rail window: the tabs it shows right now (null before the backend has them). */
  async getRailTabs(): Promise<RailSnapshot | null> {
    if (!isTauriRuntime()) return null;
    return invoke<RailSnapshot | null>("get_rail_tabs");
  },

  async onRailUpdated(handler: (snapshot: RailSnapshot) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen<RailSnapshot>("rail:updated", (e) => handler(e.payload));
  },

  /** While a tab is dragged, its rail keeps the mouse even outside the tab. */
  async setRailInteracting(active: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("set_rail_interacting", { active });
  },

  /** Saves a tab's place along its edge (`offset` from the rail start, logical px). */
  async moveRailTab(id: string, offset: number): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("move_rail_tab", { id, offset });
  },

  /**
   * Shows a native context menu at the pointer (it is not clipped by a slim window).
   * The menu is built once per set of labels and reused, so right-clicks do not pile up
   * native menu objects; only the actions change between calls.
   */
  async showContextMenu(items: Array<{ text: string; action: () => void }>): Promise<void> {
    if (!isTauriRuntime()) return;
    const key = JSON.stringify(items.map((item) => item.text));
    contextMenuActions = items.map((item) => item.action);
    if (!contextMenu || contextMenu.key !== key) {
      const previous = contextMenu;
      const { Menu } = await import("@tauri-apps/api/menu");
      const menu = await Menu.new({
        items: items.map((item, index) => ({
          id: `ctx-${index}`,
          text: item.text,
          action: () => contextMenuActions[index]?.(),
        })),
      });
      contextMenu = { key, menu };
      void previous?.menu.close().catch(() => {});
    }
    await contextMenu.menu.popup();
  },

  /** The backend is about to free this note window: save now. */
  async onFlushRequest(handler: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen("note:flush-now", () => handler());
  },

  /** Turns this note window's glass and shadow off or on (off while it fades away into
   *  its edge tab: they would linger as an empty grey box). `keepShadow` turns only the
   *  glass off and leaves the shadow, whose toggling jolts the window (while it folds). */
  async setWindowGlass(enabled: boolean, options?: { keepShadow?: boolean }): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("set_note_window_glass", { enabled, keepShadow: options?.keepShadow ?? false });
  },

  /** The backend showed this (docked) window again beside its edge: play the opening. */
  async onDockShown(handler: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen("note:dock-shown", () => handler());
  },

  /** The user moved on to another program while this note was open beside its edge: it goes
   * back into its tab. */
  async onTuckRequested(handler: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen("note:tuck", () => handler());
  },

  async onReminderDue(handler: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen("note:reminder-due", () => handler());
  },

  /** Shows this window in front of the others once, without taking the focus: the user
   * may be typing in another program when a reminder comes due. */
  async raiseCurrentWindowForAttention(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("raise_window_for_attention");
  },

  async onNotesChanged(handler: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen("notes:changed", () => handler());
  },

  async onLocaleChanged(
    handler: (locale: "tr" | "en") => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) {
      mockLocaleListeners.add(handler);
      return () => {
        mockLocaleListeners.delete(handler);
      };
    }
    return listen<string>("settings:locale-changed", (event) => {
      handler(event.payload === "en" ? "en" : "tr");
    });
  },

  async onFilesDropped(
    handler: (items: DroppedFileItem[]) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return getCurrentWindow().listen<DroppedFileItem[]>(
      "note:files-dropped",
      (event) => handler(event.payload)
    );
  },
};
