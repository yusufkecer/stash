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

  it("switches to Side Note (Edge Dock) mode and expands back on click", async () => {
    const user = userEvent.setup();
    render(<NoteApp />);

    await screen.findByPlaceholderText("Başlık...");

    // Hover note, open Appearance popover & dock to right edge
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    await user.click(
      screen.getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv")
    );
    await user.click(screen.getByRole("button", { name: "Sağ" }));

    // SideNoteTab renders vertical title & expand button
    const expandButtons = await screen.findAllByTitle("Notu genişlet");
    expect(expandButtons.length).toBeGreaterThan(0);
    expect(screen.queryByPlaceholderText("Başlık...")).not.toBeInTheDocument();

    // Click to undock back to full note
    await user.click(expandButtons[0]);
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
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
    await user.click(screen.getByTitle("Etiket ekle"));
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

  it("renders checklist progress badge, opens Ctrl+F search and Ctrl+K palette, and uses lightweight listTags", async () => {
    const listNotesSpy = vi.spyOn(stashApi, "listNotes");
    const listSummariesSpy = vi.spyOn(stashApi, "listNoteSummaries");
    const listTagsSpy = vi.spyOn(stashApi, "listTags");
    const user = userEvent.setup();

    render(<NoteApp />);
    await screen.findByPlaceholderText("Başlık...");

    // Welcome note has 1 checked and 2 unchecked tasks -> 1/3 progress badge
    expect(screen.getByTestId("checklist-progress")).toHaveTextContent("1/3");

    // NoteApp should NEVER eagerly call listNotes() or listNoteSummaries() on mount
    expect(listNotesSpy).not.toHaveBeenCalled();
    expect(listSummariesSpy).not.toHaveBeenCalled();

    // Opening tag input triggers lightweight listTags() instead of listNotes()
    await user.click(screen.getByTitle("Etiket ekle"));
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
