import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { NoteApp } from "./NoteApp";

describe("NoteApp — end-to-end sticky note interactions", () => {
  beforeEach(() => {
    window.history.replaceState({}, "", "/note.html?id=welcome-preview");
  });

  it("loads the note, renders TipTap content and saves title changes on flush/close", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    const titleInput = await screen.findByPlaceholderText("Başlık...");
    expect(titleInput).toHaveValue("Stash'e Hoş Geldin");
    expect(screen.getByText("Başlangıç")).toBeInTheDocument();
    expect(screen.getByText("Kısayollar")).toBeInTheDocument();

    await user.clear(titleInput);
    await user.type(titleInput, "Sprint Notları");

    // Hover note to reveal hover-only titlebar, then immediately click Close
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    fireEvent.click(
      screen.getByTitle("Notu Gizle (Hub'dan geri açılabilir)")
    );

    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.title).toBe("Sprint Notları");
      expect(saved.window.is_open).toBe(false);
    });
  });

  it("a docked note's window opens beside the edge; Esc/arrow tuck it, detach undocks", async () => {
    await stashApi.setDocked("welcome-preview", "right");
    const setDockOpen = vi.spyOn(stashApi, "setDockOpen");
    render(<NoteApp />);

    // The tucked tab lives on the edge rail: this window is the note opened beside the edge
    const titleInput = await screen.findByPlaceholderText("Başlık...");
    expect(titleInput).toBeInTheDocument();
    expect(screen.getByTestId("note-shell").className).toContain("dock-in-right");

    // Esc tucks it back (the backend then hides and frees the window)
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));

    // The spine on the edge side (the unfolded tab, showing the title) tucks it too
    setDockOpen.mockClear();
    const spine = screen.getByTestId("dock-spine");
    expect(spine).toHaveTextContent("Stash'e Hoş Geldin");
    fireEvent.click(spine);
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));

    // And so does the header arrow
    setDockOpen.mockClear();
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    const arrow = (await screen.findAllByTitle("Kenara geri kapat (Esc)")).find(
      (el) => el.dataset.testid !== "dock-spine"
    );
    fireEvent.click(arrow!);
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));

    // Detach from the header turns it back into a normal floating note
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    fireEvent.click(screen.getByTitle("Kenardan ayır"));
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.dock_side).toBeNull();
    });
    // Detached: no edge animation, it settles in as a free note instead
    expect(screen.getByTestId("note-shell").className).not.toContain("dock-in-right");
    expect(screen.queryByTestId("dock-spine")).not.toBeInTheDocument();
    setDockOpen.mockRestore();
  });

  it("a reminder that just came due expands the note and flashes it until clicked", async () => {
    // Seed: collapsed note whose reminder fired 10 seconds ago
    await stashApi.getNote("welcome-preview");
    const key = "stash_phase2_mock_notes_v1";
    const notes = JSON.parse(localStorage.getItem(key) ?? "[]");
    for (const n of notes) {
      if (n.id === "welcome-preview") {
        n.reminder_at = new Date(Date.now() - 10_000).toISOString();
        n.reminder_notified = true;
        n.window.is_collapsed = true;
      }
    }
    localStorage.setItem(key, JSON.stringify(notes));

    render(<NoteApp />);
    await waitFor(() => {
      expect(screen.getByTestId("note-shell").className).toContain("reminder-flash");
    });
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.is_collapsed).toBe(false);
    });

    fireEvent.pointerDown(screen.getByTestId("note-shell"));
    await waitFor(() => {
      expect(screen.getByTestId("note-shell").className).not.toContain("reminder-flash");
    });
  });

  it("accent dot toggles keep-open: hides the close button and is saved", async () => {
    render(<NoteApp />);
    await screen.findByPlaceholderText("Başlık...");
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));

    const closeTitle = "Notu Gizle (Hub'dan geri açılabilir)";
    expect(screen.getByTitle(closeTitle)).toBeInTheDocument();

    fireEvent.click(screen.getByTitle("Kapatılamaz yap (gizleme butonunu kaldırır)"));
    await waitFor(() => {
      expect(screen.queryByTitle(closeTitle)).toBeNull();
    });
    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.window.keep_open).toBe(true);
    });

    // Clicking the dot again makes the note closable
    fireEvent.click(
      screen.getByTitle("Hep açık: kapatılamaz (kapatılabilir yapmak için tıkla)")
    );
    await waitFor(() => {
      expect(screen.getByTitle(closeTitle)).toBeInTheDocument();
    });
  });

  it("toggles Pin, Lock (read-only badge) and Collapse (roll-up) via buttons and keyboard shortcuts", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    const titleInput = await screen.findByPlaceholderText("Başlık...");

    // Hover note to reveal titlebar controls, then toggle Pin
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(screen.getByTitle("Her Zaman Üstte Tut"));
    await waitFor(() =>
      expect(screen.getByTitle("Üstte Sabitlemeyi Kaldır")).toBeInTheDocument()
    );

    // Lock via Ctrl+L shortcut
    fireEvent.keyDown(window, { key: "l", ctrlKey: true });
    await waitFor(() => {
      expect(screen.getByText("Salt okunur")).toBeInTheDocument();
      expect(titleInput).toHaveAttribute("readonly");
    });

    // Unlock via button
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    fireEvent.click(screen.getByTitle("Kilidi Aç (Ctrl+L)"));
    await waitFor(() => {
      expect(screen.queryByText("Salt okunur")).not.toBeInTheDocument();
    });

    // Collapse via Ctrl+M -> editor body disappears, title preview appears in header
    fireEvent.keyDown(window, { key: "m", ctrlKey: true });
    await waitFor(() => {
      expect(screen.queryByPlaceholderText("Başlık...")).not.toBeInTheDocument();
      expect(screen.getByTitle("Genişlet (Ctrl+M)")).toBeInTheDocument();
    });

    // Expand back
    await user.click(screen.getByTitle("Genişlet (Ctrl+M)"));
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
  });

  it("docks to an edge from the Appearance menu after saving pending edits", async () => {
    const user = userEvent.setup();
    const setDocked = vi.spyOn(stashApi, "setDocked");
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    // Hover note, open Appearance popover & dock to right edge
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(
      screen.getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv")
    );
    await user.click(screen.getByRole("button", { name: "Sağ" }));

    // The note becomes a tab on the shared edge rail (the backend frees this window)
    await waitFor(() => expect(setDocked).toHaveBeenCalledWith("welcome-preview", "right"));
    expect((await stashApi.getNote("welcome-preview")).window.dock_side).toBe("right");
    setDocked.mockRestore();
  });

  it("supports Appearance controls: color theme, opacity slider, font zoom and Ctrl+Scroll", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(
      screen.getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv")
    );

    // Switch color theme to Adaçayı (sage)
    await user.click(screen.getByTitle("Adaçayı"));
    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.color).toBe("sage");
    });

    // Adjust opacity slider
    const slider = screen.getByRole("slider");
    fireEvent.change(slider, { target: { value: "75" } });
    expect(screen.getByText("75%")).toBeInTheDocument();

    // Zoom with Ctrl+Scroll wheel event (updates both popover label & footer toast)
    fireEvent.wheel(window, { ctrlKey: true, deltaY: -100 });
    expect((await screen.findAllByText("108%")).length).toBeGreaterThanOrEqual(
      1
    );

    // Reset zoom with Ctrl+0
    fireEvent.keyDown(window, { key: "0", ctrlKey: true });
    expect((await screen.findAllByText("100%")).length).toBeGreaterThanOrEqual(
      1
    );
  });

  it("manages Note Tabs: switch, add 3rd tab, inline rename and delete tab", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    // Switch to 2nd tab ("Kısayollar")
    await user.click(screen.getByText("Kısayollar"));
    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.active_tab_id).toBe("tab-2");
    });

    // Add 3rd tab via "+" button in tab bar
    await user.click(screen.getByTitle("Yeni Sekme Ekle (En fazla 3)"));
    expect(await screen.findByText("Sayfa 3")).toBeInTheDocument();

    // Double click to rename 3rd tab
    await user.dblClick(screen.getByText("Sayfa 3"));
    const renameInput = screen.getByDisplayValue("Sayfa 3");
    await user.clear(renameInput);
    await user.type(renameInput, "Fikirler{Enter}");
    expect(await screen.findByText("Fikirler")).toBeInTheDocument();

    // Delete a tab
    const closeTabButtons = screen.getAllByTitle("Sekmeyi Kapat");
    await user.click(closeTabButtons[2]);
    await waitFor(() => {
      expect(screen.queryByText("Fikirler")).not.toBeInTheDocument();
    });
  });

  it("sets and removes a Reminder via the Reminder popover", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(screen.getByTitle("Hatırlatıcı Ayarla"));
    await user.click(screen.getByRole("button", { name: "15 dk sonra" }));

    // Active reminder pill should render with remove button
    const removeBtn = await screen.findByTitle("Hatırlatıcıyı Kaldır");
    expect(removeBtn).toBeInTheDocument();

    const savedWithReminder = await stashApi.getNote("welcome-preview");
    expect(savedWithReminder.reminder_at).not.toBeNull();

    // Clear reminder from footer pill
    await user.click(removeBtn);
    await waitFor(async () => {
      const cleared = await stashApi.getNote("welcome-preview");
      expect(cleared.reminder_at).toBeNull();
    });
  });

  it("triggers Archive and Trash actions from the Appearance popover", async () => {
    const archiveSpy = vi.spyOn(stashApi, "setArchived");
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(
      screen.getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv")
    );
    await user.click(screen.getByRole("button", { name: "Arşivle" }));

    await waitFor(() => {
      expect(archiveSpy).toHaveBeenCalledWith("welcome-preview", true);
    });
    archiveSpy.mockRestore();
  });

  it("adds and removes tags directly inside the sticky note", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");
    expect(screen.getByText("rehber")).toBeInTheDocument();

    // Click "+ etiket" button and add a new tag
    // The # toolbar button reacts on mousedown and the toolbar is pointer-events:none until hovered
    fireEvent.mouseDown(screen.getByTitle("Etiket Ekle"));
    const tagInput = screen.getByPlaceholderText("etiket...");
    await user.type(tagInput, "#Proje{Enter}");

    expect(await screen.findByText("proje")).toBeInTheDocument();
    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.tags).toEqual(["rehber", "proje"]);
    });

    // Remove the "rehber" tag
    await user.click(screen.getByTitle("#rehber etiketini kaldır"));
    await waitFor(async () => {
      const saved = await stashApi.getNote("welcome-preview");
      expect(saved.tags).toEqual(["proje"]);
    });
  });

  it("shows no checklist counter, opens Ctrl+F search and Ctrl+K palette, and uses lightweight listTags", async () => {
    const listNotesSpy = vi.spyOn(stashApi, "listNotes");
    const listSummariesSpy = vi.spyOn(stashApi, "listNoteSummaries");
    const listTagsSpy = vi.spyOn(stashApi, "listTags");

    render(<NoteApp />);
    await screen.findByPlaceholderText("Başlık...");

    // The welcome note has a checklist, but the note no longer shows a progress counter
    expect(screen.queryByTestId("checklist-progress")).toBeNull();

    // NoteApp should NEVER eagerly call listNotes() or listNoteSummaries() on mount
    expect(listNotesSpy).not.toHaveBeenCalled();
    expect(listSummariesSpy).not.toHaveBeenCalled();

    // Opening tag input triggers lightweight listTags() instead of listNotes()
    // The # toolbar button reacts on mousedown and the toolbar is pointer-events:none until hovered
    fireEvent.mouseDown(screen.getByTitle("Etiket Ekle"));
    await waitFor(() => {
      expect(listTagsSpy).toHaveBeenCalledTimes(1);
    });
    expect(listNotesSpy).not.toHaveBeenCalled();
    expect(listSummariesSpy).not.toHaveBeenCalled();

    // Ctrl+F toggles in-note search bar
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    expect(
      await screen.findByPlaceholderText("Not içinde ara...")
    ).toBeInTheDocument();

    // Ctrl+K opens Command Palette (uses lightweight listNoteSummaries, never listNotes)
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(
      await screen.findByPlaceholderText(
        "Not, #etiket, şablon veya komut ara..."
      )
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(listSummariesSpy).toHaveBeenCalledTimes(1);
    });
    expect(listNotesSpy).not.toHaveBeenCalled();

    listNotesSpy.mockRestore();
    listSummariesSpy.mockRestore();
    listTagsSpy.mockRestore();
  });
});
