import { afterEach, describe, expect, it, vi } from "vitest";

const {
  invokeMock,
  convertFileSrcMock,
  availableMonitorsMock,
  primaryMonitorMock,
  cursorPositionMock,
  outerPositionMock,
  scaleFactorMock,
  setPositionMock,
} = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  convertFileSrcMock: vi.fn((path: string) => `asset://localhost/${encodeURIComponent(path)}`),
  availableMonitorsMock: vi.fn().mockResolvedValue([]),
  primaryMonitorMock: vi.fn().mockResolvedValue(null),
  cursorPositionMock: vi.fn().mockResolvedValue({ x: 0, y: 0 }),
  outerPositionMock: vi.fn().mockResolvedValue({ x: 0, y: 0 }),
  scaleFactorMock: vi.fn().mockResolvedValue(1),
  setPositionMock: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
  convertFileSrc: convertFileSrcMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    close: vi.fn().mockResolvedValue(undefined),
    minimize: vi.fn().mockResolvedValue(undefined),
    listen: vi.fn().mockResolvedValue(() => {}),
    outerPosition: outerPositionMock,
    scaleFactor: scaleFactorMock,
    setPosition: setPositionMock,
  }),
  currentMonitor: vi.fn().mockResolvedValue(null),
  primaryMonitor: primaryMonitorMock,
  availableMonitors: availableMonitorsMock,
  cursorPosition: cursorPositionMock,
  PhysicalPosition: class PhysicalPosition {
    readonly kind = "physical";
    constructor(
      public x: number,
      public y: number
    ) {}
  },
  LogicalPosition: class LogicalPosition {
    readonly kind = "logical";
    constructor(
      public x: number,
      public y: number
    ) {}
  },
}));

import { stashApi, toDisplayAssetUrl } from "./tauri";

describe("stashApi — offline mock lifecycle", () => {
  afterEach(() => {
    delete window.__TAURI_INTERNALS__;
    invokeMock.mockReset();
    convertFileSrcMock.mockClear();
  });

  it("seeds welcome note and creates, reads, updates and styles notes", async () => {
    const initial = await stashApi.listNotes();
    expect(initial.length).toBe(1);
    expect(initial[0].tabs.length).toBe(2);

    const created = await stashApi.createNote({
      title: "Alışveriş",
      color: "sage",
      content: "<p>Kahve</p>",
      plain_text: "Kahve",
    });

    expect(created.title).toBe("Alışveriş");
    expect(created.color).toBe("sage");
    expect(created.tabs).toHaveLength(1);

    const updated = await stashApi.updateTabContent({
      note_id: created.id,
      tab_id: created.tabs[0].id,
      note_title: "Market",
      content: "<p>Kahve ve süt</p>",
      plain_text: "Kahve ve süt",
    });
    expect(updated.title).toBe("Market");
    expect(updated.tabs[0].plain_text).toBe("Kahve ve süt");

    const styled = await stashApi.updateStyle(created.id, {
      color: "sky",
      opacity: 0.78,
      font_scale: 1.2,
    });
    expect(styled.color).toBe("sky");
    expect(styled.window.opacity).toBe(0.78);
    expect(styled.window.font_scale).toBe(1.2);
  });

  it("manages Note Tabs: add (max 5), rename, switch active, delete (min 1)", async () => {
    const note = await stashApi.createNote({ title: "Çoklu Sekme" });
    const tab1 = note.tabs[0].id;

    const withTwo = await stashApi.addNoteTab(note.id, "İkinci");
    expect(withTwo.tabs).toHaveLength(2);
    expect(withTwo.active_tab_id).toBe(withTwo.tabs[1].id);

    const withThree = await stashApi.addNoteTab(note.id);
    expect(withThree.tabs).toHaveLength(3);
    expect(withThree.tabs[2].title).toBe("Sayfa 3");

    await stashApi.addNoteTab(note.id, "Dördüncü");
    const withFive = await stashApi.addNoteTab(note.id, "Beşinci");
    expect(withFive.tabs).toHaveLength(5);

    // 6th tab must be ignored (max 5)
    const stillFive = await stashApi.addNoteTab(note.id, "Altıncı");
    expect(stillFive.tabs).toHaveLength(5);
    for (const extra of stillFive.tabs.slice(3)) {
      await stashApi.deleteNoteTab(note.id, extra.id);
    }

    const renamed = await stashApi.renameNoteTab(note.id, withTwo.tabs[1].id, "Notlarım");
    expect(renamed.tabs[1].title).toBe("Notlarım");

    const switched = await stashApi.setActiveTab(note.id, tab1);
    expect(switched.active_tab_id).toBe(tab1);

    const afterDelete = await stashApi.deleteNoteTab(note.id, withTwo.tabs[1].id);
    expect(afterDelete.tabs).toHaveLength(2);
    expect(afterDelete.tabs.map((t) => t.position)).toEqual([0, 1]);

    // Deleting down to 1 tab works; deleting last remaining tab is prevented
    const oneLeft = await stashApi.deleteNoteTab(note.id, afterDelete.tabs[1].id);
    expect(oneLeft.tabs).toHaveLength(1);
    const cannotDeleteLast = await stashApi.deleteNoteTab(note.id, oneLeft.tabs[0].id);
    expect(cannotDeleteLast.tabs).toHaveLength(1);
  });

  it("handles window controls: pin, lock, collapse, edge dock, close, reopen", async () => {
    const note = await stashApi.createNote({ title: "Pencere Testi" });

    const pinned = await stashApi.setPinned(note.id, true);
    expect(pinned.window.is_pinned).toBe(true);

    const locked = await stashApi.setLocked(note.id, true);
    expect(locked.window.is_locked).toBe(true);

    const hidden = await stashApi.setObscured(note.id, true);
    expect(hidden.window.is_obscured).toBe(true);
    // The Hub sees it through the light summaries too
    const summary = (await stashApi.listNoteSummaries()).find((n) => n.id === note.id);
    expect(summary?.window.is_obscured).toBe(true);
    expect((await stashApi.setObscured(note.id, false)).window.is_obscured).toBe(false);

    const docked = await stashApi.setDocked(note.id, "right");
    expect(docked.window.dock_side).toBe("right");
    expect(docked.window.is_collapsed).toBe(false);

    const collapsed = await stashApi.setCollapsed(note.id, true);
    expect(collapsed.window.is_collapsed).toBe(true);
    expect(collapsed.window.dock_side).toBeNull();

    await stashApi.closeNote(note.id);
    const closed = await stashApi.getNote(note.id);
    expect(closed.window.is_open).toBe(false);

    const reopened = await stashApi.openNote(note.id);
    expect(reopened.window.is_open).toBe(true);
  });

  it("handles archive, trash, restore, permanent delete, emptyTrash and reminders", async () => {
    const n1 = await stashApi.createNote({ title: "Arşivlik" });
    const n2 = await stashApi.createNote({ title: "Çöplük" });

    const archived = await stashApi.setArchived(n1.id, true);
    expect(archived.is_archived).toBe(true);
    expect(archived.window.is_open).toBe(false);

    const trashed = await stashApi.moveToTrash(n2.id);
    expect(trashed.deleted_at).not.toBeNull();
    expect(trashed.window.is_open).toBe(false);

    const restored = await stashApi.restoreFromTrash(n2.id);
    expect(restored.deleted_at).toBeNull();

    const reminderIso = "2026-12-09T09:00:00.000Z";
    const withReminder = await stashApi.setReminder(n2.id, reminderIso);
    expect(withReminder.reminder_at).toBe(reminderIso);
    expect(withReminder.reminder_notified).toBe(false);

    const clearedReminder = await stashApi.setReminder(n2.id, null);
    expect(clearedReminder.reminder_at).toBeNull();

    // Trash again and empty trash
    await stashApi.moveToTrash(n2.id);
    const removedCount = await stashApi.emptyTrash();
    expect(removedCount).toBe(1);

    const remaining = await stashApi.listNotes();
    expect(remaining.find((n) => n.id === n2.id)).toBeUndefined();
    expect(remaining.find((n) => n.id === n1.id)).toBeDefined();

    await stashApi.deletePermanently(n1.id);
    const finalNotes = await stashApi.listNotes();
    expect(finalNotes.find((n) => n.id === n1.id)).toBeUndefined();
  });

  it("rejects unknown tab_id in updateTabContent without overwriting tab 0", async () => {
    const note = await stashApi.createNote({
      title: "Korunan",
      content: "<p>Orijinal</p>",
      plain_text: "Orijinal",
    });

    await expect(
      stashApi.updateTabContent({
        note_id: note.id,
        tab_id: "stale-deleted-tab-id",
        content: "<p>Ezilen</p>",
        plain_text: "Ezilen",
      })
    ).rejects.toThrow("Tab not found");

    const intact = await stashApi.getNote(note.id);
    expect(intact.tabs[0].plain_text).toBe("Orijinal");
  });

  it("imports JSON backup safely without overwriting newer local notes and persists hub theme & autostart", async () => {
    const note = await stashApi.createNote({ title: "Çarşamba Sürümü" });
    const olderBackup = {
      ...note,
      title: "Pazartesi Eski Sürüm",
      updated_at: "2020-01-01T00:00:00.000Z",
    };
    const missingNote = {
      ...note,
      id: "imported-1",
      title: "Yedekten Gelen",
    };

    const importedCount = await stashApi.importNotesJson(
      JSON.stringify([olderBackup, missingNote])
    );
    expect(importedCount).toBe(1);

    // Newer local note preserved
    expect((await stashApi.getNote(note.id)).title).toBe("Çarşamba Sürümü");
    // Missing note restored closed
    const loaded = await stashApi.getNote("imported-1");
    expect(loaded.title).toBe("Yedekten Gelen");
    expect(loaded.window.is_open).toBe(false);

    expect(await stashApi.getHubTheme()).toBe("amber");
    expect(await stashApi.setHubTheme("sage")).toBe("sage");
    expect(await stashApi.getHubTheme()).toBe("sage");

    expect(await stashApi.getAutostartEnabled()).toBe(false);
    expect(await stashApi.setAutostartEnabled(true)).toBe(true);
    expect(await stashApi.getAutostartEnabled()).toBe(true);
  });
});

describe("stashApi — Tauri Rust IPC command contract", () => {
  afterEach(() => {
    delete window.__TAURI_INTERNALS__;
    invokeMock.mockReset();
    convertFileSrcMock.mockClear();
  });

  it("invokes exact Rust command names and parameter shapes when in Tauri runtime", async () => {
    window.__TAURI_INTERNALS__ = {};
    invokeMock.mockResolvedValue({});

    await stashApi.addNoteTab("n-1", "Kodlar");
    expect(invokeMock).toHaveBeenLastCalledWith("add_note_tab", {
      noteId: "n-1",
      title: "Kodlar",
    });

    await stashApi.renameNoteTab("n-1", "t-1", "Yeni Ad");
    expect(invokeMock).toHaveBeenLastCalledWith("rename_note_tab", {
      noteId: "n-1",
      tabId: "t-1",
      title: "Yeni Ad",
    });

    await stashApi.setReminder("n-1", "2026-12-09T09:00:00.000Z");
    expect(invokeMock).toHaveBeenLastCalledWith("set_note_reminder", {
      id: "n-1",
      reminderAt: "2026-12-09T09:00:00.000Z",
    });

    await stashApi.importNotesJson("[]");
    expect(invokeMock).toHaveBeenLastCalledWith("import_notes_json", {
      jsonContent: "[]",
    });

    await stashApi.setHubTheme("amber");
    expect(invokeMock).toHaveBeenLastCalledWith("set_hub_theme", {
      color: "amber",
    });

    await stashApi.applyBulkNoteStyle({ opacity: 0.8, fontScale: 1.1 });
    expect(invokeMock).toHaveBeenLastCalledWith("apply_bulk_note_style", {
      opacity: 0.8,
      fontScale: 1.1,
    });

    await stashApi.setObscured("n-1", true);
    expect(invokeMock).toHaveBeenLastCalledWith("set_note_obscured", {
      id: "n-1",
      obscured: true,
    });

    await stashApi.dockAllNotes("right");
    expect(invokeMock).toHaveBeenLastCalledWith("dock_all_notes", {
      side: "right",
    });

    await stashApi.updateNoteTags("n-1", ["iş", "kod"]);
    expect(invokeMock).toHaveBeenLastCalledWith("update_note_tags", {
      id: "n-1",
      tags: ["iş", "kod"],
    });

    invokeMock.mockResolvedValueOnce("C:\\Users\\test\\AppData\\attachments\\drop.png");
    const droppedAsset = await stashApi.copyDroppedImage("C:\\Users\\test\\Desktop\\drop.png");
    expect(invokeMock).toHaveBeenLastCalledWith("copy_dropped_image", {
      sourcePath: "C:\\Users\\test\\Desktop\\drop.png",
    });
    expect(droppedAsset).toContain("asset://localhost/");

    invokeMock.mockResolvedValueOnce("C:\\Users\\test\\attachments\\pic.png");
    const assetUrl = await stashApi.savePastedImage("data:image/png;base64,AA==", "image/png");
    expect(invokeMock).toHaveBeenLastCalledWith("save_pasted_image", {
      input: {
        base64_data: "data:image/png;base64,AA==",
        mime_type: "image/png",
      },
    });
    expect(convertFileSrcMock).toHaveBeenCalledWith("C:\\Users\\test\\attachments\\pic.png");
    expect(assetUrl).toContain("asset://localhost/");
  });

  it("leaves data:, http(s): and asset: URLs untouched in toDisplayAssetUrl", () => {
    window.__TAURI_INTERNALS__ = {};
    expect(toDisplayAssetUrl("data:image/png;base64,abc")).toBe("data:image/png;base64,abc");
    expect(toDisplayAssetUrl("https://example.com/a.png")).toBe("https://example.com/a.png");
    expect(toDisplayAssetUrl("asset://localhost/a.png")).toBe("asset://localhost/a.png");
    expect(convertFileSrcMock).not.toHaveBeenCalled();
  });

  it("returns lightweight NoteSummary entries without HTML content in listNoteSummaries", async () => {
    const summaries = await stashApi.listNoteSummaries();
    expect(summaries.length).toBeGreaterThanOrEqual(1);
    const welcome = summaries.find((n) => n.id === "welcome-preview");
    expect(welcome).toBeDefined();
    expect(welcome?.tab_count).toBe(2);
    expect(welcome?.checklist_done).toBe(1);
    expect(welcome?.checklist_total).toBe(3);
    expect("content" in (welcome?.tabs[0] ?? {})).toBe(false);
  });

  it("routes revealCurrentWindow through backend reveal_window command in Tauri runtime", async () => {
    window.__TAURI_INTERNALS__ = {};
    invokeMock.mockResolvedValueOnce(undefined);
    await stashApi.revealCurrentWindow();
    expect(invokeMock).toHaveBeenLastCalledWith("reveal_window");
  });

  it("preserves full physical bounds and workArea on Windows/Linux in getMonitorRects", async () => {
    window.__TAURI_INTERNALS__ = {};
    availableMonitorsMock.mockResolvedValueOnce([
      {
        position: { x: 0, y: 0 },
        size: { width: 3024, height: 1964 },
        workArea: {
          position: { x: 0, y: 74 },
          size: { width: 3024, height: 1810 },
        },
        scaleFactor: 2,
      },
      {
        position: { x: 3024, y: 0 },
        size: { width: 1920, height: 1080 },
        scaleFactor: 1,
      },
    ]);

    const rects = await stashApi.getMonitorRects();
    expect(rects).toEqual([
      {
        x: 0,
        y: 0,
        width: 3024,
        height: 1964,
        workArea: { x: 0, y: 74, width: 3024, height: 1810 },
        scaleFactor: 2,
      },
      {
        x: 3024,
        y: 0,
        width: 1920,
        height: 1080,
        workArea: { x: 3024, y: 0, width: 1920, height: 1080 },
        scaleFactor: 1,
      },
    ]);

    setPositionMock.mockClear();
    await stashApi.setWindowPhysicalPosition(100.4, 200.6);
    expect(setPositionMock).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "physical", x: 100, y: 201 })
    );
  });

  it("normalizes mixed-DPI macOS monitors, cursor, and window positions into unified logical points", async () => {
    window.__TAURI_INTERNALS__ = {};
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      // 2x Retina primary (logical 1512x982) + 1x external (logical 1920x1080 at x=1512)
      availableMonitorsMock.mockResolvedValueOnce([
        {
          position: { x: 0, y: 0 },
          size: { width: 3024, height: 1964 },
          workArea: {
            position: { x: 0, y: 74 },
            size: { width: 3024, height: 1810 },
          },
          scaleFactor: 2,
        },
        {
          position: { x: 1512, y: 0 },
          size: { width: 1920, height: 1080 },
          workArea: {
            position: { x: 1512, y: 0 },
            size: { width: 1920, height: 1080 },
          },
          scaleFactor: 1,
        },
      ]);

      const rects = await stashApi.getMonitorRects();
      expect(rects).toEqual([
        {
          x: 0,
          y: 0,
          width: 1512,
          height: 982,
          workArea: { x: 0, y: 37, width: 1512, height: 905 },
          scaleFactor: 1,
        },
        {
          x: 1512,
          y: 0,
          width: 1920,
          height: 1080,
          workArea: { x: 1512, y: 0, width: 1920, height: 1080 },
          scaleFactor: 1,
        },
      ]);

      // tao cursor_position() multiplies global logical coords by primary monitor scaleFactor (2)
      primaryMonitorMock.mockResolvedValueOnce({ scaleFactor: 2 });
      cursorPositionMock.mockResolvedValueOnce({ x: 3024, y: 500 });
      expect(await stashApi.getCursorPosition()).toEqual({ x: 1512, y: 250 });

      // outerPosition() uses the window's own monitor scaleFactor
      outerPositionMock.mockResolvedValueOnce({ x: 600, y: 400 });
      scaleFactorMock.mockResolvedValueOnce(2);
      expect(await stashApi.getWindowPhysicalPosition()).toEqual({ x: 300, y: 200 });

      // setWindowPhysicalPosition uses LogicalPosition on macOS
      setPositionMock.mockClear();
      await stashApi.setWindowPhysicalPosition(1512.2, 120.7);
      expect(setPositionMock).toHaveBeenCalledWith(
        expect.objectContaining({ kind: "logical", x: 1512, y: 121 })
      );
    } finally {
      platformSpy.mockRestore();
    }
  });

  it("caches primary monitor scale and avoids per-frame primaryMonitor() IPC on macOS", async () => {
    window.__TAURI_INTERNALS__ = {};
    primaryMonitorMock.mockClear();
    cursorPositionMock.mockClear();

    // Non-macOS returns 1 without calling primaryMonitor()
    expect(await stashApi.getPrimaryMonitorScale()).toBe(1);
    expect(primaryMonitorMock).not.toHaveBeenCalled();

    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    const dprSpy = vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(2);
    try {
      primaryMonitorMock.mockResolvedValueOnce({ scaleFactor: 2 });
      expect(await stashApi.getPrimaryMonitorScale()).toBe(2);

      primaryMonitorMock.mockResolvedValueOnce(null);
      expect(await stashApi.getPrimaryMonitorScale()).toBe(1);

      // When primaryScale is supplied, getCursorPosition skips primaryMonitor()
      primaryMonitorMock.mockClear();
      cursorPositionMock.mockResolvedValueOnce({ x: 3024, y: 500 });
      expect(await stashApi.getCursorPosition(2)).toEqual({ x: 1512, y: 250 });
      expect(primaryMonitorMock).not.toHaveBeenCalled();

      // When primaryScale is omitted and primaryMonitor() returns null, fall back to 1 (NOT devicePixelRatio)
      primaryMonitorMock.mockResolvedValueOnce(null);
      cursorPositionMock.mockResolvedValueOnce({ x: 800, y: 400 });
      expect(await stashApi.getCursorPosition()).toEqual({ x: 800, y: 400 });
      expect(primaryMonitorMock).toHaveBeenCalledTimes(1);

      // getWindowPhysicalPosition fetches outerPosition() and scaleFactor() in parallel on macOS
      let resolveOuter!: (val: { x: number; y: number }) => void;
      outerPositionMock.mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveOuter = resolve;
          })
      );
      scaleFactorMock.mockClear();
      scaleFactorMock.mockResolvedValueOnce(2);
      const posPromise = stashApi.getWindowPhysicalPosition();
      expect(scaleFactorMock).toHaveBeenCalledTimes(1);
      resolveOuter({ x: 1000, y: 600 });
      expect(await posPromise).toEqual({ x: 500, y: 300 });
    } finally {
      dprSpy.mockRestore();
      platformSpy.mockRestore();
    }
  });

  it("returns the Stash macOS Application Support backups path in browser preview fallback", async () => {
    delete window.__TAURI_INTERNALS__;
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      expect(await stashApi.openBackupsFolder()).toBe(
        "~/Library/Application Support/Stash/backups"
      );
    } finally {
      platformSpy.mockRestore();
    }
  });
});
