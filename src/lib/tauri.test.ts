import { afterEach, describe, expect, it, vi } from "vitest";

const { invokeMock, convertFileSrcMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  convertFileSrcMock: vi.fn((path: string) => `asset://localhost/${encodeURIComponent(path)}`),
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
  }),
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

  it("manages Note Tabs: add (max 3), rename, switch active, delete (min 1)", async () => {
    const note = await stashApi.createNote({ title: "Çoklu Sekme" });
    const tab1 = note.tabs[0].id;

    const withTwo = await stashApi.addNoteTab(note.id, "İkinci");
    expect(withTwo.tabs).toHaveLength(2);
    expect(withTwo.active_tab_id).toBe(withTwo.tabs[1].id);

    const withThree = await stashApi.addNoteTab(note.id);
    expect(withThree.tabs).toHaveLength(3);
    expect(withThree.tabs[2].title).toBe("Sayfa 3");

    // 4th tab must be ignored (max 3)
    const stillThree = await stashApi.addNoteTab(note.id, "Dördüncü");
    expect(stillThree.tabs).toHaveLength(3);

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

  it("imports JSON backup notes safely and persists autostart flag", async () => {
    const note = await stashApi.createNote({ title: "Yedeklenecek" });
    const backupJson = JSON.stringify([
      { ...note, id: "imported-1", title: "Yedekten Gelen" },
    ]);

    const importedCount = await stashApi.importNotesJson(backupJson);
    expect(importedCount).toBe(1);

    const loaded = await stashApi.getNote("imported-1");
    expect(loaded.title).toBe("Yedekten Gelen");
    expect(loaded.window.is_open).toBe(false);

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
});
