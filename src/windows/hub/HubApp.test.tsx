import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { HubApp } from "./HubApp";

describe("HubApp — notes library, search, archive, trash, autostart and backup", () => {
  it("lists notes and searches across both titles and secondary tabs", async () => {
    const user = userEvent.setup();
    await stashApi.createNote({
      title: "Backend Planı",
      plain_text: "SQLite WAL performans testi",
    });

    render(<HubApp />);

    expect(await screen.findByText("Stash'e Hoş Geldin")).toBeInTheDocument();
    expect(screen.getByText("Backend Planı")).toBeInTheDocument();

    // Search text that ONLY exists in welcome note's 2nd tab ("5 sekmeye kadar")
    const searchInput = screen.getByPlaceholderText(
      "Tüm not ve sekmelerde ara... (Ctrl+F)"
    );
    await user.type(searchInput, "5 sekmeye kadar");

    expect(screen.getByText("Stash'e Hoş Geldin")).toBeInTheDocument();
    expect(screen.queryByText("Backend Planı")).not.toBeInTheDocument();

    // Non-matching search shows empty message
    await user.clear(searchInput);
    await user.type(searchInput, "hiç-olmayan-kelime-xyz");
    expect(
      screen.getByText("Aramanla eşleşen not bulunamadı")
    ).toBeInTheDocument();
  });

  it("uses the backend full-text search results to filter the list", async () => {
    const user = userEvent.setup();
    const backend = await stashApi.createNote({ title: "Backend Planı" });
    // Backend says only this note matches, even though the local preview text would not
    const search = vi.spyOn(stashApi, "searchNotes").mockResolvedValue([backend.id]);

    render(<HubApp />);
    expect(await screen.findByText("Stash'e Hoş Geldin")).toBeInTheDocument();

    await user.type(
      screen.getByPlaceholderText("Tüm not ve sekmelerde ara... (Ctrl+F)"),
      "uzun metnin sonundaki kelime"
    );

    await waitFor(() => {
      expect(search).toHaveBeenCalledWith("uzun metnin sonundaki kelime");
      expect(screen.getByText("Backend Planı")).toBeInTheDocument();
      expect(screen.queryByText("Stash'e Hoş Geldin")).not.toBeInTheDocument();
    });
    search.mockRestore();
  });

  it("creates a new note and moves notes across Active -> Archive -> Trash -> Restore -> Empty Trash", async () => {
    const user = userEvent.setup();
    render(<HubApp />);

    expect(await screen.findByText("Stash'e Hoş Geldin")).toBeInTheDocument();

    // Create a new note via "+ Yeni Not"
    await user.click(screen.getByRole("button", { name: "Yeni Not" }));
    expect(await screen.findByText("Başlıksız Not")).toBeInTheDocument();

    // Archive the first visible note
    const archiveButtons = screen.getAllByTitle("Arşivle");
    await user.click(archiveButtons[0]);

    // Switch to Archive section
    await user.click(screen.getByRole("button", { name: /Arşiv \(1\)/ }));
    expect(await screen.findByTitle("Arşivden Çıkar")).toBeInTheDocument();

    // Move archived note to Trash
    await user.click(screen.getByTitle("Çöp Kutusuna Taşı"));

    // Switch to Trash section
    await user.click(screen.getByRole("button", { name: /Çöp \(1\)/ }));
    expect(await screen.findByTitle("Geri Yükle")).toBeInTheDocument();

    // Restore note from Trash
    await user.click(screen.getByTitle("Geri Yükle"));
    await waitFor(() => {
      expect(screen.getByText("Çöp kutusu boş")).toBeInTheDocument();
    });

    // Go back to Active, trash a note, then Empty Trash (requires 2-step confirmation)
    await user.click(screen.getByRole("button", { name: /Notlar \(2\)/ }));
    const trashButtons = await screen.findAllByTitle("Çöp Kutusuna Taşı");
    await user.click(trashButtons[0]);

    await user.click(screen.getByRole("button", { name: /Çöp \(1\)/ }));
    await user.click(screen.getByRole("button", { name: "Çöpü Boşalt" }));
    // First click arms confirmation without deleting yet
    const confirmEmptyBtn = await screen.findByRole("button", {
      name: "Emin misin? Onayla",
    });
    expect(screen.queryByText("Çöp kutusu boş")).not.toBeInTheDocument();

    // Second click confirms permanent deletion
    await user.click(confirmEmptyBtn);
    expect(
      await screen.findByText("1 not kalıcı olarak silindi")
    ).toBeInTheDocument();
  });

  it("changes Hub-only theme and applies bulk opacity, font scale and edge docking to active notes", async () => {
    const user = userEvent.setup();
    const second = await stashApi.createNote({
      title: "İkinci Not",
      color: "sky",
    });

    render(<HubApp />);
    await screen.findByText("Stash'e Hoş Geldin");

    await user.click(screen.getByTitle("Yönetici Ana Teması"));
    await user.click(screen.getByTitle("Adaçayı"));

    // Hub theme changes to sage, while individual note color stays untouched (sky)
    await waitFor(async () => {
      expect(await stashApi.getHubTheme()).toBe("sage");
      expect((await stashApi.getNote(second.id)).color).toBe("sky");
    });

    // Bulk font scale +10%
    await user.click(screen.getByTitle("Tüm Notları Büyüt"));
    await waitFor(async () => {
      expect((await stashApi.getNote(second.id)).window.font_scale).toBe(1.1);
      expect((await stashApi.getNote("welcome-preview")).window.font_scale).toBe(
        1.1
      );
    });

    // Bulk opacity slider
    const opacitySlider = screen.getByLabelText("Toplu Opaklık");
    fireEvent.change(opacitySlider, { target: { value: "70" } });
    await waitFor(async () => {
      expect((await stashApi.getNote(second.id)).window.opacity).toBe(0.7);
    });

    // Bulk dock all open notes to Left edge
    await user.click(screen.getByRole("button", { name: "Sol" }));
    await waitFor(async () => {
      expect((await stashApi.getNote(second.id)).window.dock_side).toBe("left");
      expect((await stashApi.getNote("welcome-preview")).window.dock_side).toBe(
        "left"
      );
    });
  });

  it("toggles Windows Autostart and exports / imports backups", async () => {
    const user = userEvent.setup();
    const exportSpy = vi
      .spyOn(stashApi, "exportNotes")
      .mockResolvedValue("stash-export.md");

    render(<HubApp />);
    await screen.findByText("Stash'e Hoş Geldin");

    // Toggle autostart
    await user.click(screen.getByText("Windows ile otomatik başlat"));
    expect(
      await screen.findByText("Windows açılışında otomatik başlatma açıldı")
    ).toBeInTheDocument();
    expect(await stashApi.getAutostartEnabled()).toBe(true);

    // Export Markdown
    await user.click(screen.getByRole("button", { name: "Markdown" }));
    expect(exportSpy).toHaveBeenCalledWith("markdown");
    expect(
      await screen.findByText("Dışa aktarıldı: stash-export.md")
    ).toBeInTheDocument();

    // Import JSON backup
    const existing = await stashApi.listNotes();
    const backupFile = new File(
      [
        JSON.stringify([
          { ...existing[0], id: "backup-99", title: "Yedekten Geri Gelen Not" },
        ]),
      ],
      "stash-backup.json",
      { type: "application/json" }
    );
    // jsdom File.prototype.text polyfill safeguard
    if (!backupFile.text) {
      Object.defineProperty(backupFile, "text", {
        value: async () =>
          JSON.stringify([
            {
              ...existing[0],
              id: "backup-99",
              title: "Yedekten Geri Gelen Not",
            },
          ]),
      });
    }

    const fileInput = document.querySelector(
      'input[type="file"]'
    ) as HTMLInputElement;
    fireEvent.change(fileInput, { target: { files: [backupFile] } });

    expect(
      await screen.findByText("1 not başarıyla içe aktarıldı")
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Yedekten Geri Gelen Not")
    ).toBeInTheDocument();

    exportSpy.mockRestore();
  });

  it("shows checklists and code on cards as they look in the note, with tags below the preview", async () => {
    await stashApi.createNote({
      title: "Sürüm adımları",
      tags: ["iş"],
      content:
        '<ul data-type="taskList"><li data-type="taskItem" data-checked="true"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Etiketle</p></div></li>' +
        '<li data-type="taskItem" data-checked="false"><label><input type="checkbox"><span></span></label><div><p>Yayınla</p></div></li></ul>' +
        "<pre><code>npm run build</code></pre>",
      plain_text: "Etiketle\nYayınla\nnpm run build",
    });

    render(<HubApp />);

    const title = await screen.findByText("Sürüm adımları");
    const card = title.closest(".group") as HTMLElement;
    const preview = card.querySelector('[data-testid="note-card-preview"]')!;
    expect(preview.querySelector('[data-checked="true"]')).toHaveTextContent("Etiketle");
    expect(preview.querySelector('[data-checked="false"]')).toHaveTextContent("Yayınla");
    expect(preview.querySelector('[data-preview-kind="code"]')).toHaveTextContent("npm run build");

    // The tags sit outside the preview, so a long preview cannot push them out of the card
    const tags = card.querySelector('[data-testid="hub-card-tags"]')!;
    expect(tags).toHaveTextContent("iş");
    expect(preview.contains(tags)).toBe(false);
    expect(tags.className).toContain("shrink-0");
  });

  it("hides the preview of a hidden note but still finds it by title", async () => {
    const user = userEvent.setup();
    const secret = await stashApi.createNote({
      title: "Wi-Fi şifreleri",
      plain_text: "router admin parolası 7f3k",
    });
    await stashApi.setObscured(secret.id, true);

    render(<HubApp />);

    expect(await screen.findByText("Wi-Fi şifreleri")).toBeInTheDocument();
    expect(screen.queryByText(/router admin/)).not.toBeInTheDocument();
    const preview = screen.getByTestId("hub-obscured-preview");
    expect(preview).toHaveTextContent("Gizli not");
    // Other notes keep their previews
    expect(screen.getAllByTestId("hub-obscured-preview")).toHaveLength(1);

    const search = screen.getByPlaceholderText(/Tüm not ve sekmelerde ara/);
    await user.type(search, "Wi-Fi");
    expect(await screen.findByText("Wi-Fi şifreleri")).toBeInTheDocument();
    expect(screen.queryByText(/router admin/)).not.toBeInTheDocument();

    // Its text is out of search, so a word from it cannot point at the note
    await user.clear(search);
    await user.type(search, "7f3k");
    await waitFor(() => expect(screen.queryByText("Wi-Fi şifreleri")).not.toBeInTheDocument());
  });

  it("filters notes by tag pills and searches by #tag", async () => {
    const user = userEvent.setup();
    const tagged = await stashApi.createNote({
      title: "API Tasarımı",
      plain_text: "Endpoint listesi",
    });
    await stashApi.updateNoteTags(tagged.id, ["backend"]);

    render(<HubApp />);
    expect(await screen.findByText("API Tasarımı")).toBeInTheDocument();
    expect(screen.getByText("Stash'e Hoş Geldin")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "backend" }));
    expect(screen.getByText("API Tasarımı")).toBeInTheDocument();
    expect(screen.queryByText("Stash'e Hoş Geldin")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Tümü" }));
    expect(screen.getByText("Stash'e Hoş Geldin")).toBeInTheDocument();
  });

  it("clears tag filter when switching to Trash so untagged trashed notes stay visible", async () => {
    const user = userEvent.setup();
    const tagged = await stashApi.createNote({
      title: "Etiketli Aktif",
      tags: ["iş"],
    });
    const trashedUntagged = await stashApi.createNote({
      title: "Çöpteki Etiketsiz Not",
    });
    await stashApi.moveToTrash(trashedUntagged.id);

    render(<HubApp />);
    expect(await screen.findByText(tagged.title)).toBeInTheDocument();

    // Select #iş filter in Active, then switch to Trash
    await user.click(screen.getByRole("button", { name: "iş" }));
    await user.click(screen.getByRole("button", { name: /Çöp \(1\)/ }));

    // Untagged trashed note MUST be visible in Trash
    expect(await screen.findByText("Çöpteki Etiketsiz Not")).toBeInTheDocument();
  });

  it("creates notes from ready-made templates and opens Ctrl+K Command Palette", async () => {
    const user = userEvent.setup();
    render(<HubApp />);
    await screen.findByText("Stash'e Hoş Geldin");

    // Open template dropdown and pick "Günlük Plan"
    await user.click(
      screen.getByTitle("Şablondan veya panodan yeni not oluştur")
    );
    await user.click(screen.getByText("Günlük Plan"));

    expect(
      await screen.findByText(/Günlük Plan —/)
    ).toBeInTheDocument();
    // Checklist progress pill (0/3) renders on the new template card
    expect(screen.getByText("0/3")).toBeInTheDocument();

    // Open Ctrl+K Command Palette
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const paletteInput = await screen.findByPlaceholderText(
      "Not, #etiket, şablon veya komut ara..."
    );
    expect(paletteInput).toBeInTheDocument();
    await user.type(paletteInput, "Toplantı");
    expect(screen.getByText("Toplantı Notu")).toBeInTheDocument();
  });

  it("switches UI language live between Turkish (TR) and English (EN)", async () => {
    const user = userEvent.setup();
    render(<HubApp />);
    await screen.findByText("Stash'e Hoş Geldin");

    // Default Turkish
    expect(screen.getByRole("button", { name: "Yeni Not" })).toBeInTheDocument();

    // Switch to English
    await user.click(screen.getByRole("button", { name: "en" }));
    expect(await screen.findByRole("button", { name: "New Note" })).toBeInTheDocument();
    expect(
      screen.getByPlaceholderText("Search all notes & tabs... (Ctrl+F)")
    ).toBeInTheDocument();
    expect(await stashApi.getAppLocale()).toBe("en");

    // Switch back to Turkish
    await user.click(screen.getByRole("button", { name: "tr" }));
    expect(await screen.findByRole("button", { name: "Yeni Not" })).toBeInTheDocument();
  });

  it("uses macOS Cmd shortcuts, login autostart wording, and ⌃⌥V clipboard label on macOS", async () => {
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      const user = userEvent.setup();
      render(<HubApp />);
      await screen.findByText("Stash'e Hoş Geldin");

      expect(
        screen.getByPlaceholderText("Tüm not ve sekmelerde ara... (⌘F)")
      ).toBeInTheDocument();
      expect(screen.getByText("Oturum açılışında otomatik başlat")).toBeInTheDocument();

      // Template menu displays ⌃⌥V instead of Alt+Shift+V
      await user.click(screen.getByTitle("Şablondan veya panodan yeni not oluştur"));
      expect(screen.getByText("⌃⌥V")).toBeInTheDocument();

      // Cmd+K opens Command Palette on macOS, while Ctrl+K and Cmd+Shift+K do not
      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
      fireEvent.keyDown(window, { key: "k", metaKey: true, shiftKey: true });
      expect(
        screen.queryByPlaceholderText("Not, #etiket, şablon veya komut ara...")
      ).not.toBeInTheDocument();

      fireEvent.keyDown(window, { key: "k", metaKey: true });
      expect(
        await screen.findByPlaceholderText("Not, #etiket, şablon veya komut ara...")
      ).toBeInTheDocument();
    } finally {
      platformSpy.mockRestore();
    }
  });
});
