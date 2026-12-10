import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

  it("a docked note opens out of its tab once shown; Esc and the arrow tuck it, detach undocks", async () => {
    await stashApi.setDocked("welcome-preview", "right");
    const setDockOpen = vi.spyOn(stashApi, "setDockOpen");
    const setCollapsed = vi.spyOn(stashApi, "setCollapsed");
    render(<NoteApp />);

    // The tucked tab lives on the edge rail: this window is the note opened beside the edge.
    // It slides out only once its window is on screen.
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
    const frame = screen.getByTestId("dock-frame");
    await waitFor(() => expect(frame.className).toContain("dock-in-right"));

    // Header chips instead of the title bar: title chip, tuck arrow, actions; no collapsing
    const header = screen.getByTestId("docked-header");
    expect(within(header).getByText("Stash'e Hoş Geldin")).toBeInTheDocument();
    expect(screen.queryByTitle("Daralt (Ctrl+M)")).not.toBeInTheDocument();
    // A double click on the chips does nothing beside the edge; the tuck chip puts it away
    fireEvent.doubleClick(header);
    expect(setDockOpen).not.toHaveBeenCalledWith("welcome-preview", false);
    fireEvent.click(within(header).getByTitle("Kenara geri kapat (Esc)"));
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));
    expect(setCollapsed).not.toHaveBeenCalled();

    // Its menus open right under the chips, and their own chip closes them again
    const user = userEvent.setup();
    const edgeTitle = /Kenara Sabitle/;
    await user.click(within(header).getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv"));
    expect(screen.getByText(edgeTitle)).toBeInTheDocument();
    await user.click(within(header).getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv"));
    await waitFor(() => expect(screen.queryByText(edgeTitle)).not.toBeInTheDocument());

    // Tucked: drawn invisible while hidden, so showing the window again never flashes
    await waitFor(() => expect(frame.className).toContain("dock-pre"));
    const reopen = () => act(() => void window.dispatchEvent(new Event("focus")));
    reopen();
    await waitFor(() => expect(frame.className).toContain("dock-in-right"));

    // Esc tucks it back (the backend then hides and frees the window)
    setDockOpen.mockClear();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));
    await waitFor(() => expect(frame.className).toContain("dock-pre"));

    // Picking the edge it is already on just tucks it (sliding back) as well
    reopen();
    await waitFor(() => expect(frame.className).toContain("dock-in-right"));
    setDockOpen.mockClear();
    const setDocked = vi.spyOn(stashApi, "setDocked");
    await user.click(within(header).getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv"));
    await user.click(screen.getByRole("button", { name: "Sağ" }));
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));
    expect(setDocked).not.toHaveBeenCalled();
    await waitFor(() => expect(frame.className).toContain("dock-pre"));
    setDocked.mockRestore();

    // And so does the arrow chip
    reopen();
    setDockOpen.mockClear();
    fireEvent.click(within(header).getByTitle("Kenara geri kapat (Esc)"));
    await waitFor(() => expect(setDockOpen).toHaveBeenCalledWith("welcome-preview", false));

    // Detach turns it back into a normal floating note, keeping the same note mounted (its
    // editor's undo history and caret survive)
    reopen();
    const shellBefore = screen.getByTestId("note-shell");
    fireEvent.click(within(header).getByTitle("Kenardan ayır"));
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.dock_side).toBeNull();
    });
    await waitFor(() => expect(screen.queryByTestId("dock-frame")).not.toBeInTheDocument());
    expect(screen.getByTestId("note-shell").className).not.toMatch(/(^|\s)dock-(in|out|pre)/);
    expect(screen.getByTestId("note-shell")).toBe(shellBefore);
    setDockOpen.mockRestore();
    setCollapsed.mockRestore();
  });

  it("collapse folds the note into its pill first; expand unfolds it after the window grows", async () => {
    const setCollapsed = vi.spyOn(stashApi, "setCollapsed");
    render(<NoteApp />);
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
    const shell = screen.getByTestId("note-shell");

    fireEvent.mouseEnter(shell);
    // A double click folds it once
    fireEvent.click(screen.getByTitle("Daralt (Ctrl+M)"));
    fireEvent.click(screen.getByTitle("Daralt (Ctrl+M)"));
    // The fold plays before the window shrinks, with the pill fading in over the note so
    // the real pill that takes its place looks the same
    await waitFor(() => expect(shell.className).toContain("note-fold"));
    expect(setCollapsed).not.toHaveBeenCalled();
    const replica = screen.getByTestId("pill-replica");
    expect(replica).toHaveAttribute("aria-hidden");
    // Last in the shell, so the note's own title bar stays its first child (the one that
    // cross-fades with the copy)
    expect(shell.lastElementChild).toBe(replica);
    expect(shell.firstElementChild?.tagName).toBe("HEADER");
    // No background of its own (the note's shows through, as under the real pill), and only
    // drawn: no button tooltips that would double the real title bar's
    expect(replica.style.backgroundColor).toBe("");
    expect(replica.querySelector("[title]")).toBeNull();
    expect(screen.getAllByTitle("Daralt (Ctrl+M)")).toHaveLength(1);
    await waitFor(() => expect(setCollapsed).toHaveBeenCalledWith("welcome-preview", true));
    // Held folded (pill copy on top) until the window is pill-sized
    expect(shell.className).toContain("note-folded");
    expect(screen.getByTestId("pill-replica")).toBeInTheDocument();
    await waitFor(() => expect(shell.className).not.toContain("note-fold"));
    expect(screen.queryByTestId("pill-replica")).not.toBeInTheDocument();
    expect(setCollapsed).toHaveBeenCalledTimes(1);

    // Expanding: held folded while the window grows, then unfolds and settles
    fireEvent.mouseEnter(shell);
    fireEvent.click(screen.getByTitle("Genişlet (Ctrl+M)"));
    await waitFor(() => expect(setCollapsed).toHaveBeenCalledWith("welcome-preview", false));
    await waitFor(() => expect(shell.className).toContain("note-unfold"));
    // The pill copy fades out over the opening note
    expect(screen.getByTestId("pill-replica")).toBeInTheDocument();
    await waitFor(() => expect(shell.className).not.toMatch(/note-(unfold|folded)/));
    expect(screen.queryByTestId("pill-replica")).not.toBeInTheDocument();
    expect(screen.getByTestId("note-shell")).toBe(shell);
    setCollapsed.mockRestore();
  });

  it("with reduced motion, collapse and expand skip the animation and the expanded note gets its glass back", async () => {
    const matchMedia = window.matchMedia;
    window.matchMedia = ((query: string) => ({
      matches: query.includes("prefers-reduced-motion"),
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    })) as unknown as typeof window.matchMedia;
    const setCollapsed = vi.spyOn(stashApi, "setCollapsed");
    const setGlass = vi.spyOn(stashApi, "setWindowGlass");
    try {
      render(<NoteApp />);
      expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
      const shell = screen.getByTestId("note-shell");

      fireEvent.mouseEnter(shell);
      fireEvent.click(screen.getByTitle("Daralt (Ctrl+M)"));
      await waitFor(() => expect(setCollapsed).toHaveBeenCalledWith("welcome-preview", true));
      expect(shell.className).not.toContain("note-fold");
      // Collapsing leaves the glass to the backend, which drops it for the pill
      expect(setGlass).not.toHaveBeenCalled();

      fireEvent.mouseEnter(shell);
      fireEvent.click(await screen.findByTitle("Genişlet (Ctrl+M)"));
      await waitFor(() => expect(setCollapsed).toHaveBeenCalledWith("welcome-preview", false));
      await waitFor(() => expect(setGlass).toHaveBeenCalledWith(true));
      expect(setGlass).not.toHaveBeenCalledWith(false);
    } finally {
      window.matchMedia = matchMedia;
      setCollapsed.mockRestore();
      setGlass.mockRestore();
    }
  });

  it("detaching lifts the note off its edge, then shows it as a free note with no motion of its own", async () => {
    await stashApi.setDocked("welcome-preview", "left");
    render(<NoteApp />);
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
    const frame = screen.getByTestId("dock-frame");
    await waitFor(() => expect(frame.className).toContain("dock-in-left"));

    // A double click detaches it once. Fake time from here (still advancing on its own, for
    // waitFor): every timer the detach starts can then be run out at once below
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const setDocked = vi.spyOn(stashApi, "setDocked");
    const detach = within(screen.getByTestId("docked-header")).getByTitle("Kenardan ayır");
    fireEvent.click(detach);
    fireEvent.click(detach);
    await waitFor(() => expect(frame.className).toContain("dock-lift-left"));
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.dock_side).toBeNull();
    });
    // The free note is shown as it is (Windows fades its window in, glass and shadow
    // together): no motion of its own inside the window, no glass switched on afterwards
    const reveal = vi.spyOn(stashApi, "revealCurrentWindow");
    const setGlass = vi.spyOn(stashApi, "setWindowGlass");
    await waitFor(() => expect(screen.queryByTestId("dock-frame")).not.toBeInTheDocument());
    const shell = screen.getByTestId("note-shell");
    await waitFor(() => expect(reveal).toHaveBeenCalled());
    expect(shell.className).not.toMatch(/undock|dock-away|note-fold|note-unfold/);
    // Nothing left to play later either
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(shell.className).not.toMatch(/undock|dock-away|note-fold|note-unfold/);
    expect(setGlass).not.toHaveBeenCalled();
    expect(setDocked).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
    setDocked.mockRestore();
    reveal.mockRestore();
    setGlass.mockRestore();
  });

  it("docking a free note hides its window as it is: no glass switched off, no motion inside", async () => {
    const setGlass = vi.spyOn(stashApi, "setWindowGlass");
    const setDocked = vi.spyOn(stashApi, "setDocked");
    render(<NoteApp />);
    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
    const shell = screen.getByTestId("note-shell");

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.click(await screen.findByText("Sağ Kenara Sabitle (Side Note)"));
    // Straight to the backend, which hides the window; Windows fades it out whole
    await waitFor(() => expect(setDocked).toHaveBeenCalledWith("welcome-preview", "right"));
    expect(shell.className).not.toMatch(/dock-away/);
    expect(setGlass).not.toHaveBeenCalled();
    // Still drawn as the free note while it fades (the page is docked already), then as a
    // docked note
    expect(screen.queryByTestId("dock-frame")).not.toBeInTheDocument();
    expect(screen.getByPlaceholderText("Başlık...")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId("dock-frame")).toBeInTheDocument());
    setGlass.mockRestore();
    setDocked.mockRestore();
  });

  it("a docked note tucked away while its page was starting stays drawn tucked", async () => {
    await stashApi.setDocked("welcome-preview", "right");
    // The backend kept the window hidden (another note opened on its edge meanwhile)
    const reveal = vi.spyOn(stashApi, "revealCurrentWindow").mockResolvedValue(false);
    render(<NoteApp />);

    expect(await screen.findByPlaceholderText("Başlık...")).toBeInTheDocument();
    await waitFor(() => expect(reveal).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(screen.getByTestId("dock-frame").className).toContain("dock-pre");
    reveal.mockRestore();
    await stashApi.setDocked("welcome-preview", null);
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
    const setGlass = vi.spyOn(stashApi, "setWindowGlass");

    render(<NoteApp />);
    await waitFor(() => {
      expect(screen.getByTestId("note-shell").className).toContain("reminder-flash");
    });
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.is_collapsed).toBe(false);
    });
    // The pill had no glass: the note the reminder expanded asks for it back
    await waitFor(() => expect(setGlass).toHaveBeenCalledWith(true));
    setGlass.mockRestore();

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

  it("hides the content behind a blur until shown, and hides it again when focus leaves", async () => {
    render(<NoteApp />);
    await screen.findByPlaceholderText("Başlık...");
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));
    const content = screen.getByTestId("note-content");
    expect(content).not.toHaveAttribute("aria-hidden");

    fireEvent.click(screen.getByTitle("İçeriği gizle"));
    await waitFor(() => expect(content).toHaveAttribute("aria-hidden", "true"));
    expect(content.style.filter).toContain("blur");
    // The title stays readable
    expect(screen.getByPlaceholderText("Başlık...")).toHaveValue("Stash'e Hoş Geldin");
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.is_obscured).toBe(true);
    });

    // Shown for now, with no extra button; leaving the window hides it again
    fireEvent.click(screen.getByRole("button", { name: "Göster" }));
    expect(content).not.toHaveAttribute("aria-hidden");
    expect(screen.queryByRole("button", { name: "Tekrar gizle" })).not.toBeInTheDocument();
    act(() => void window.dispatchEvent(new Event("blur")));
    expect(content).toHaveAttribute("aria-hidden", "true");

    // While hidden, the editor cannot be reached (no blind typing), and the cover
    // shows the note on a double click too
    expect(content).toHaveAttribute("inert");
    fireEvent.doubleClick(screen.getByTestId("obscured-cover"));
    expect(content).not.toHaveAttribute("inert");
    act(() => void window.dispatchEvent(new Event("blur")));

    // Searching a hidden note (Ctrl+F) shows it; closing the search does not show it again
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    await waitFor(() => expect(content).not.toHaveAttribute("aria-hidden"));
    act(() => void window.dispatchEvent(new Event("blur")));
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    expect(content).toHaveAttribute("aria-hidden", "true");

    // A quiet eye hint marks it in the title bar while not hovered
    fireEvent.mouseLeave(screen.getByTestId("note-shell"));
    expect(screen.getByTestId("titlebar-hints").querySelector("svg")).not.toBeNull();
    fireEvent.mouseEnter(screen.getByTestId("note-shell"));

    // Turned off for good
    fireEvent.click(screen.getByTitle("Gizlemeyi kapat"));
    await waitFor(() => expect(content).not.toHaveAttribute("aria-hidden"));
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.is_obscured).toBe(false);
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
    // The fold is over (a click while it still plays is ignored)
    await waitFor(() =>
      expect(screen.getByTestId("note-shell").className).not.toMatch(/note-fold/)
    );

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
    await user.click(screen.getByTitle("Yeni Sekme Ekle (En fazla 5)"));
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

  it("hides the content from the Ctrl+K palette too", async () => {
    render(<NoteApp />);
    await screen.findByPlaceholderText("Başlık...");

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const input = await screen.findByPlaceholderText("Not, #etiket, şablon veya komut ara...");
    fireEvent.change(input, { target: { value: "gizle" } });
    fireEvent.click(await screen.findByText("İçeriği gizle", { selector: "*:not(button[title])" }));

    await waitFor(() =>
      expect(screen.getByTestId("note-content")).toHaveAttribute("aria-hidden", "true")
    );
    await waitFor(async () => {
      expect((await stashApi.getNote("welcome-preview")).window.is_obscured).toBe(true);
    });
  });

  it("supports macOS Cmd shortcuts, Cmd+Shift+M collapse, Cmd+/-/= zoom, and smooth trackpad pinch zoom", async () => {
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      render(<NoteApp />);
      await screen.findByPlaceholderText("Başlık...");

      // Cmd+F opens search, whereas plain Ctrl+F does not trigger on macOS
      fireEvent.keyDown(window, { key: "f", ctrlKey: true });
      expect(screen.queryByPlaceholderText("Not içinde ara...")).not.toBeInTheDocument();

      fireEvent.keyDown(window, { key: "f", metaKey: true });
      expect(await screen.findByPlaceholderText("Not içinde ara...")).toBeInTheDocument();

      // Cmd+K opens palette with macOS shortcut hints
      fireEvent.keyDown(window, { key: "k", metaKey: true });
      expect(
        await screen.findByPlaceholderText("Not, #etiket, şablon veya komut ara...")
      ).toBeInTheDocument();
      expect(screen.getByText("⌘N")).toBeInTheDocument();
      expect(screen.getByText("⌃⌥V")).toBeInTheDocument();
      fireEvent.keyDown(window, { key: "Escape" });

      // Cmd+= zooms in by 10% (100% -> 110%), Cmd+- zooms out (110% -> 100%)
      fireEvent.keyDown(window, { key: "=", metaKey: true });
      expect(await screen.findByText("110%")).toBeInTheDocument();
      fireEvent.keyDown(window, { key: "-", metaKey: true });
      expect(await screen.findByText("100%")).toBeInTheDocument();

      // Trackpad pinch-to-zoom (ctrlKey=true on macOS) scales delta proportionally instead of ±8%
      fireEvent.wheel(window, { ctrlKey: true, metaKey: false, deltaY: -4 });
      expect(await screen.findByText("102%")).toBeInTheDocument();

      // Cmd+0 resets back to 100%
      fireEvent.keyDown(window, { key: "0", metaKey: true });
      expect(await screen.findByText("100%")).toBeInTheDocument();

      // Horizontal Cmd+Scroll (deltaY === 0) must NEVER zoom out
      fireEvent.wheel(window, { metaKey: true, deltaX: 50, deltaY: 0 });
      expect(screen.getByText("100%")).toBeInTheDocument();

      // Gentle trackpad pinch ticks (|deltaY| = 0.6 -> +0.003 per tick) accumulate smoothly across ticks
      // and debounce stashApi.updateStyle instead of flooding IPC per tick
      const updateStyleSpy = vi.spyOn(stashApi, "updateStyle");
      try {
        updateStyleSpy.mockClear();
        for (let i = 0; i < 6; i++) {
          fireEvent.wheel(window, { ctrlKey: true, metaKey: false, deltaY: -0.6 });
        }
        // Debounced: not called synchronously 6 times (assert before async findByText)
        expect(updateStyleSpy).not.toHaveBeenCalled();
        // 6 * 0.003 = +0.018 -> 102%
        expect(await screen.findByText("102%")).toBeInTheDocument();
        await waitFor(() => {
          expect(updateStyleSpy).toHaveBeenCalledTimes(1);
          expect(updateStyleSpy).toHaveBeenCalledWith("welcome-preview", {
            font_scale: 1.02,
          });
        });
      } finally {
        updateStyleSpy.mockRestore();
      }

      // Plain Cmd+M on macOS must NOT collapse (reserved for macOS Minimize); Cmd+Shift+M collapses
      fireEvent.keyDown(window, { key: "m", metaKey: true, shiftKey: false });
      expect(screen.getByPlaceholderText("Başlık...")).toBeInTheDocument();
      expect(screen.queryByTitle("Genişlet (⌘⇧M)")).not.toBeInTheDocument();

      // Cmd+Shift+M collapses the note on macOS
      fireEvent.keyDown(window, { key: "M", metaKey: true, shiftKey: true });
      await waitFor(() => {
        expect(screen.getByTitle("Genişlet (⌘⇧M)")).toBeInTheDocument();
      });
    } finally {
      platformSpy.mockRestore();
    }
  });

  it("preserves optimistic font scale when stale note:updated arrives mid-debounce or while updateStyle is in-flight", async () => {
    let noteUpdatedHandler: ((note: Awaited<ReturnType<typeof stashApi.getNote>>) => void) | null =
      null;
    const onNoteUpdatedSpy = vi
      .spyOn(stashApi, "onNoteUpdated")
      .mockImplementation(async (handler) => {
        noteUpdatedHandler = handler;
        return () => {
          noteUpdatedHandler = null;
        };
      });

    let resolveStyle!: (note: Awaited<ReturnType<typeof stashApi.getNote>>) => void;
    const baseNote = await stashApi.getNote("welcome-preview");
    const updateStyleSpy = vi.spyOn(stashApi, "updateStyle").mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveStyle = resolve;
        })
    );

    try {
      render(<NoteApp />);
      const titleInput = await screen.findByPlaceholderText("Başlık...");
      expect(titleInput.style.fontSize).toBe("16px");
      await waitFor(() => expect(noteUpdatedHandler).not.toBeNull());

      // Zoom in: 1.0 -> 1.1 (title fontSize = Math.round(16 * 1.1) = 18px)
      fireEvent.keyDown(window, { key: "=", ctrlKey: true });
      expect(titleInput.style.fontSize).toBe("18px");
      expect(updateStyleSpy).not.toHaveBeenCalled();

      // 1) Stale note:updated arrives mid-debounce with old font_scale=1.0
      act(() => {
        noteUpdatedHandler?.({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.0 },
        });
      });
      expect(titleInput.style.fontSize).toBe("18px");

      // Wait for debounce timer to dispatch updateStyle (now in-flight)
      await waitFor(() => {
        expect(updateStyleSpy).toHaveBeenCalledTimes(1);
        expect(updateStyleSpy).toHaveBeenCalledWith("welcome-preview", {
          font_scale: 1.1,
        });
      });

      // 2) Stale note:updated arrives while updateStyle is still in-flight
      act(() => {
        noteUpdatedHandler?.({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.0 },
        });
      });
      expect(titleInput.style.fontSize).toBe("18px");

      // Settle updateStyle; afterwards an external server font_scale update takes effect
      await act(async () => {
        resolveStyle({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.1 },
        });
        await Promise.resolve();
      });

      act(() => {
        noteUpdatedHandler?.({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.3 },
        });
      });
      await waitFor(() => {
        expect(titleInput.style.fontSize).toBe("21px");
      });
    } finally {
      updateStyleSpy.mockRestore();
      onNoteUpdatedSpy.mockRestore();
    }
  });

  it("awaits font scale updateStyle completion inside flushPendingSave before closing or docking", async () => {
    const baseNote = await stashApi.getNote("welcome-preview");
    let resolveFirstStyle!: (note: Awaited<ReturnType<typeof stashApi.getNote>>) => void;
    let resolveSecondStyle!: (note: Awaited<ReturnType<typeof stashApi.getNote>>) => void;
    let callCount = 0;

    const updateStyleSpy = vi.spyOn(stashApi, "updateStyle").mockImplementation(
      () =>
        new Promise((resolve) => {
          callCount += 1;
          if (callCount === 1) resolveFirstStyle = resolve;
          else resolveSecondStyle = resolve;
        })
    );
    const closeNoteSpy = vi.spyOn(stashApi, "closeNote").mockResolvedValue(undefined);
    const setDockedSpy = vi.spyOn(stashApi, "setDocked");

    try {
      render(<NoteApp />);
      await screen.findByPlaceholderText("Başlık...");

      // Case 1: Zoom (pending debounce timer) then immediately click Close
      fireEvent.keyDown(window, { key: "=", ctrlKey: true });
      fireEvent.mouseEnter(screen.getByTestId("note-shell"));
      fireEvent.click(
        screen.getByTitle("Notu Gizle (Hub'dan geri açılabilir)")
      );

      // updateStyle is flushed immediately, but closeNote waits until updateStyle settles
      expect(updateStyleSpy).toHaveBeenCalledTimes(1);
      expect(updateStyleSpy).toHaveBeenCalledWith("welcome-preview", {
        font_scale: 1.1,
      });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(closeNoteSpy).not.toHaveBeenCalled();

      await act(async () => {
        resolveFirstStyle({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.1 },
        });
      });
      await waitFor(() => {
        expect(closeNoteSpy).toHaveBeenCalledWith("welcome-preview");
      });

      // Case 2: Zoom and let debounce dispatch updateStyle so it is already in-flight, then dock
      fireEvent.keyDown(window, { key: "=", ctrlKey: true });
      await waitFor(() => {
        expect(updateStyleSpy).toHaveBeenCalledTimes(2);
      });

      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
      fireEvent.click(await screen.findByText("Sağ Kenara Sabitle (Side Note)"));

      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(setDockedSpy).not.toHaveBeenCalled();

      await act(async () => {
        resolveSecondStyle({
          ...baseNote,
          window: { ...baseNote.window, font_scale: 1.2 },
        });
      });
      await waitFor(() => {
        expect(setDockedSpy).toHaveBeenCalledWith("welcome-preview", "right");
      });
    } finally {
      updateStyleSpy.mockRestore();
      closeNoteSpy.mockRestore();
      setDockedSpy.mockRestore();
    }
  });
});
