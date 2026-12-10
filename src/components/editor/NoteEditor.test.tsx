import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import { NoteEditor } from "./NoteEditor";

describe("NoteEditor — instant formatting mark transitions", () => {
  it("immediately updates active button state and switches directly between code, italic and bold", async () => {
    render(
      <NoteEditor
        tabId="t1"
        initialContent="<p>Merhaba</p>"
        theme={getTheme("pearl")}
        fontScale={1}
        isLocked={false}
        showFormatBar={true}
        onChange={vi.fn()}
      />
    );

    const codeBtn = screen.getByTitle("Satır İçi Kod");
    const italicBtn = screen.getByTitle("İtalik (Ctrl+I)");
    const boldBtn = screen.getByTitle("Kalın (Ctrl+B)");

    expect(codeBtn).toHaveAttribute("aria-pressed", "false");
    expect(italicBtn).toHaveAttribute("aria-pressed", "false");

    // Toggle inline code on -> immediately active
    fireEvent.mouseDown(codeBtn);
    await waitFor(() => {
      expect(codeBtn).toHaveAttribute("aria-pressed", "true");
    });

    // Click Italic directly while Code is active -> unsets Code and activates Italic immediately
    fireEvent.mouseDown(italicBtn);
    await waitFor(() => {
      expect(codeBtn).toHaveAttribute("aria-pressed", "false");
      expect(italicBtn).toHaveAttribute("aria-pressed", "true");
    });

    // Click Bold while Italic is active -> both Bold & Italic stay active
    fireEvent.mouseDown(boldBtn);
    await waitFor(() => {
      expect(boldBtn).toHaveAttribute("aria-pressed", "true");
      expect(italicBtn).toHaveAttribute("aria-pressed", "true");
    });

    // Switch back to Code -> clears Bold/Italic and activates Code immediately
    fireEvent.mouseDown(codeBtn);
    await waitFor(() => {
      expect(codeBtn).toHaveAttribute("aria-pressed", "true");
      expect(boldBtn).toHaveAttribute("aria-pressed", "false");
      expect(italicBtn).toHaveAttribute("aria-pressed", "false");
    });
  });

  it("supports Heading toggle, Text Color and Highlight color selection", async () => {
    render(
      <NoteEditor
        tabId="t1"
        initialContent="<p>Renkli başlık ve yazı</p>"
        theme={getTheme("pearl")}
        fontScale={1}
        isLocked={false}
        showFormatBar={true}
        onChange={vi.fn()}
      />
    );

    // Toggle Heading H2
    const headingBtn = screen.getByTitle("Başlık (H2)");
    fireEvent.mouseDown(headingBtn);
    await waitFor(() => {
      expect(headingBtn).toHaveAttribute("aria-pressed", "true");
    });

    // Open Text Color picker and choose Mavi
    const colorBtn = screen.getByTitle("Yazı Rengi");
    fireEvent.mouseDown(colorBtn);
    fireEvent.mouseDown(screen.getByTitle("Mavi"));
    await waitFor(() => {
      expect(colorBtn).toHaveAttribute("aria-pressed", "true");
    });

    // Open Highlight picker and choose Sarı Vurgu
    const highlightBtn = screen.getByTitle("Vurgu Rengi");
    fireEvent.mouseDown(highlightBtn);
    fireEvent.mouseDown(screen.getByTitle("Sarı Vurgu"));
    await waitFor(() => {
      expect(highlightBtn).toHaveAttribute("aria-pressed", "true");
    });
  });

  it("applies selected color to the Note Main Title when title input is focused", () => {
    const onTitleColor = vi.fn();
    render(
      <NoteEditor
        tabId="t1"
        initialContent="<p>İçerik</p>"
        theme={getTheme("pearl")}
        fontScale={1}
        isLocked={false}
        showFormatBar={false}
        isTitleFocused={true}
        titleColor={null}
        onChangeTitleColor={onTitleColor}
        onChange={vi.fn()}
      />
    );

    const titleColorBtn = screen.getByTitle("Başlık Rengi");
    fireEvent.mouseDown(titleColorBtn);
    fireEvent.mouseDown(screen.getByTitle("Kırmızı"));

    expect(onTitleColor).toHaveBeenCalledWith("#DC2626");
  });

  it("copies note content to clipboard and supports Clear Content & Delete Note corner menu", async () => {
    const prevClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    const writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });

    try {
      const onChange = vi.fn();
      const onTrashNote = vi.fn();

      render(
        <NoteEditor
          tabId="t1"
          noteTitle="Toplantı"
          initialContent="<p>Önemli kararlar</p>"
          theme={getTheme("amber")}
          fontScale={1}
          isLocked={false}
          showFormatBar={true}
          onTrashNote={onTrashNote}
          onChange={onChange}
        />
      );

      // 1-click Copy Content
      fireEvent.click(screen.getByTitle("İçeriği Kopyala"));
      await waitFor(() => {
        expect(writeTextMock).toHaveBeenCalledWith("Toplantı\n\nÖnemli kararlar");
        expect(screen.getByTitle("Kopyalandı!")).toBeInTheDocument();
      });

      // Corner Clear Content action clears body without deleting note
      fireEvent.mouseDown(screen.getByTitle("İçeriği Temizle veya Notu Sil"));
      fireEvent.mouseDown(screen.getByRole("button", { name: "İçeriği Temizle" }));
      await waitFor(() => {
        expect(onChange).toHaveBeenCalledWith("<p></p>", "");
        expect(onTrashNote).not.toHaveBeenCalled();
      });

      // Corner Delete Note action triggers onTrashNote
      fireEvent.mouseDown(screen.getByTitle("İçeriği Temizle veya Notu Sil"));
      fireEvent.mouseDown(screen.getByRole("button", { name: "Notu Sil" }));
      expect(onTrashNote).toHaveBeenCalledTimes(1);
    } finally {
      if (prevClipboard) {
        Object.defineProperty(navigator, "clipboard", prevClipboard);
      } else {
        delete (navigator as unknown as Record<string, unknown>).clipboard;
      }
    }
  });

  it("still allows copying content when the note is locked (read-only)", async () => {
    const prevClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    const writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });

    try {
      render(
        <NoteEditor
          tabId="t1"
          noteTitle="SSH Komutu"
          initialContent="<p>ssh root@server</p>"
          theme={getTheme("graphite")}
          fontScale={1}
          isLocked={true}
          showFormatBar={true}
          onChange={vi.fn()}
        />
      );

      // Formatting buttons hidden, Copy button still available
      expect(screen.queryByTitle("Kalın (Ctrl+B)")).not.toBeInTheDocument();
      fireEvent.click(screen.getByTitle("İçeriği Kopyala"));
      await waitFor(() => {
        expect(writeTextMock).toHaveBeenCalledWith("SSH Komutu\n\nssh root@server");
      });
    } finally {
      if (prevClipboard) {
        Object.defineProperty(navigator, "clipboard", prevClipboard);
      } else {
        delete (navigator as unknown as Record<string, unknown>).clipboard;
      }
    }
  });

  it("refreshes editor content when externalRevision increments (e.g. JSON import of open note)", async () => {
    const { rerender } = render(
      <NoteEditor
        tabId="t1"
        externalRevision={0}
        initialContent="<p>Eski içerik</p>"
        theme={getTheme("pearl")}
        fontScale={1}
        isLocked={false}
        showFormatBar={false}
        onChange={vi.fn()}
      />
    );

    expect(screen.getByText("Eski içerik")).toBeInTheDocument();

    rerender(
      <NoteEditor
        tabId="t1"
        externalRevision={1}
        initialContent="<p>İçe aktarılan yeni içerik</p>"
        theme={getTheme("pearl")}
        fontScale={1}
        isLocked={false}
        showFormatBar={false}
        onChange={vi.fn()}
      />
    );

    await waitFor(() => {
      expect(screen.getByText("İçe aktarılan yeni içerik")).toBeInTheDocument();
    });
  });

  it("clears only completed checklist tasks and supports in-note search counter", async () => {
    const onChange = vi.fn();
    const taskHtml =
      '<ul data-type="taskList">' +
      '<li data-type="taskItem" data-checked="true"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Biten görev</p></div></li>' +
      '<li data-type="taskItem" data-checked="false"><label><input type="checkbox"><span></span></label><div><p>Açık görev ve görev</p></div></li>' +
      "</ul>";

    const { container } = render(
      <NoteEditor
        tabId="t1"
        initialContent={taskHtml}
        theme={getTheme("amber")}
        fontScale={1}
        isLocked={false}
        showFormatBar={true}
        completedTasksCount={1}
        isSearchOpen={true}
        onCloseSearch={vi.fn()}
        onChange={onChange}
      />
    );

    // Search finds 3 occurrences of "görev" and applies inline highlight decorations
    const searchInput = screen.getByPlaceholderText("Not içinde ara...");
    fireEvent.change(searchInput, { target: { value: "görev" } });
    expect(await screen.findByText("1/3")).toBeInTheDocument();
    expect(container.querySelector(".stash-search-active")).toBeInTheDocument();

    // Clear Completed Tasks removes only the checked task and live-updates search count to 1/2
    fireEvent.mouseDown(screen.getByTitle("İçeriği Temizle veya Notu Sil"));
    fireEvent.mouseDown(
      screen.getByRole("button", { name: "Tamamlananları Temizle (1)" })
    );

    await waitFor(() => {
      expect(container.textContent).not.toContain("Biten görev");
      expect(container.textContent).toContain("Açık görev ve görev");
      expect(screen.getByText("1/2")).toBeInTheDocument();
    });
  });

  it("searches across inline marks and preserves unchecked nested subtasks when clearing completed items", async () => {
    const nestedHtml =
      "<p><strong>Ctrl + V</strong> ile ekran görüntüsü</p>" +
      '<ul data-type="taskList">' +
      '<li data-type="taskItem" data-checked="true"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Üst görev</p>' +
      '<ul data-type="taskList"><li data-type="taskItem" data-checked="false"><label><input type="checkbox"><span></span></label><div><p>Açık alt görev</p></div></li></ul>' +
      "</div></li>" +
      '<li data-type="taskItem" data-checked="true"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Tamamen bitmiş görev</p></div></li>' +
      "</ul>";

    render(
      <NoteEditor
        tabId="t1"
        initialContent={nestedHtml}
        theme={getTheme("amber")}
        fontScale={1}
        isLocked={false}
        showFormatBar={true}
        completedTasksCount={2}
        isSearchOpen={true}
        onCloseSearch={vi.fn()}
        onChange={vi.fn()}
      />
    );

    // Cross-mark search ("Ctrl + V ile") must find the match spanning <strong> and plain text
    const searchInput = screen.getByPlaceholderText("Not içinde ara...");
    fireEvent.change(searchInput, { target: { value: "Ctrl + V ile" } });
    expect(await screen.findByText("1/1")).toBeInTheDocument();

    // Clear Completed Tasks must delete "Tamamen bitmiş görev" while protecting "Üst görev" -> "Açık alt görev"
    fireEvent.mouseDown(screen.getByTitle("İçeriği Temizle veya Notu Sil"));
    fireEvent.mouseDown(
      screen.getByRole("button", { name: "Tamamlananları Temizle (2)" })
    );

    await waitFor(() => {
      expect(screen.queryByText("Tamamen bitmiş görev")).not.toBeInTheDocument();
      expect(screen.getByText("Üst görev")).toBeInTheDocument();
      expect(screen.getByText("Açık alt görev")).toBeInTheDocument();
    });
  });

  it("falls back to execCommand('copy') when navigator.clipboard.writeText rejects (WKWebView)", async () => {
    const prevClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    const prevExecCommand = Object.getOwnPropertyDescriptor(document, "execCommand");
    const writeTextMock = vi.fn().mockRejectedValue(new Error("NotAllowedError"));
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });
    const execCommandMock = vi.fn().mockReturnValue(true);
    Object.defineProperty(document, "execCommand", {
      value: execCommandMock,
      configurable: true,
    });

    try {
      render(
        <NoteEditor
          tabId="t1"
          noteTitle="macOS Notu"
          initialContent="<p>Fallback kopyalama</p>"
          theme={getTheme("amber")}
          fontScale={1}
          isLocked={false}
          showFormatBar={true}
          onChange={vi.fn()}
        />
      );

      const copyBtn = screen.getByTitle("İçeriği Kopyala");
      // mouseDown preserves focus without triggering copy early
      const mouseDownEvent = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 });
      copyBtn.dispatchEvent(mouseDownEvent);
      expect(mouseDownEvent.defaultPrevented).toBe(true);
      expect(writeTextMock).not.toHaveBeenCalled();

      // Secondary click is ignored
      fireEvent.click(copyBtn, { button: 2 });
      expect(writeTextMock).not.toHaveBeenCalled();

      let activeTagDuringExec: string | undefined;
      execCommandMock.mockImplementation(() => {
        activeTagDuringExec = document.activeElement?.tagName;
        return true;
      });
      const focusSpy = vi.spyOn(HTMLTextAreaElement.prototype, "focus");
      try {
        fireEvent.click(copyBtn);
        await waitFor(() => {
          expect(writeTextMock).toHaveBeenCalledWith("macOS Notu\n\nFallback kopyalama");
          expect(execCommandMock).toHaveBeenCalledWith("copy");
          expect(screen.getByTitle("Kopyalandı!")).toBeInTheDocument();
        });
        expect(focusSpy).toHaveBeenCalledWith({ preventScroll: true });
        expect(activeTagDuringExec).toBe("TEXTAREA");
        expect(document.querySelector("textarea")).toBeNull();
      } finally {
        focusSpy.mockRestore();
      }
    } finally {
      if (prevClipboard) {
        Object.defineProperty(navigator, "clipboard", prevClipboard);
      } else {
        delete (navigator as unknown as Record<string, unknown>).clipboard;
      }
      if (prevExecCommand) {
        Object.defineProperty(document, "execCommand", prevExecCommand);
      } else {
        delete (document as unknown as Record<string, unknown>).execCommand;
      }
    }
  });

  it("does not show Copied feedback and cleans up textarea if both clipboard.writeText and execCommand fail", async () => {
    const prevClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
    const prevExecCommand = Object.getOwnPropertyDescriptor(document, "execCommand");
    const writeTextMock = vi.fn().mockRejectedValue(new Error("NotAllowedError"));
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });
    const execCommandMock = vi.fn().mockReturnValue(false);
    Object.defineProperty(document, "execCommand", {
      value: execCommandMock,
      configurable: true,
    });

    try {
      render(
        <NoteEditor
          tabId="t1"
          locale="en"
          noteTitle="Note"
          initialContent="<p>Hello</p>"
          theme={getTheme("amber")}
          fontScale={1}
          isLocked={false}
          showFormatBar={true}
          onChange={vi.fn()}
        />
      );

      fireEvent.click(screen.getByTitle("Copy Content"));
      await waitFor(() => {
        expect(execCommandMock).toHaveBeenCalledWith("copy");
      });
      expect(screen.queryByTitle("Copied!")).not.toBeInTheDocument();
      expect(document.querySelector("textarea")).toBeNull();
    } finally {
      if (prevClipboard) {
        Object.defineProperty(navigator, "clipboard", prevClipboard);
      } else {
        delete (navigator as unknown as Record<string, unknown>).clipboard;
      }
      if (prevExecCommand) {
        Object.defineProperty(document, "execCommand", prevExecCommand);
      } else {
        delete (document as unknown as Record<string, unknown>).execCommand;
      }
    }
  });

  it("ignores secondary clicks (right-click and macOS Ctrl+Click) on formatting buttons", () => {
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      render(
        <NoteEditor
          tabId="t1"
          initialContent="<p>Merhaba</p>"
          theme={getTheme("pearl")}
          fontScale={1}
          isLocked={false}
          showFormatBar={true}
          onChange={vi.fn()}
        />
      );

      const boldBtn = screen.getByTitle("Kalın (⌘B)");
      expect(boldBtn).toHaveAttribute("aria-pressed", "false");

      fireEvent.mouseDown(boldBtn, { button: 2 });
      expect(boldBtn).toHaveAttribute("aria-pressed", "false");

      fireEvent.mouseDown(boldBtn, { button: 0, ctrlKey: true });
      expect(boldBtn).toHaveAttribute("aria-pressed", "false");
    } finally {
      platformSpy.mockRestore();
    }
  });

  it("prompts and retries openExternalPath with allowExecutable=true when backend rejects an extensionless executable", async () => {
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
    const openSpy = vi
      .spyOn(stashApi, "openExternalPath")
      .mockRejectedValueOnce(new Error("EXECUTABLE_CONFIRMATION_REQUIRED"))
      .mockResolvedValueOnce(undefined);

    try {
      render(
        <NoteEditor
          tabId="t1"
          initialContent='<p><span data-type="file-chip" path="/usr/local/bin/mytool" name="mytool"></span></p>'
          theme={getTheme("pearl")}
          fontScale={1}
          isLocked={false}
          showFormatBar={false}
          onChange={vi.fn()}
        />
      );

      fireEvent.click(await screen.findByTitle("/usr/local/bin/mytool"));
      await waitFor(() => {
        expect(confirmSpy).toHaveBeenCalledTimes(1);
        expect(openSpy).toHaveBeenNthCalledWith(1, "/usr/local/bin/mytool", false);
        expect(openSpy).toHaveBeenNthCalledWith(2, "/usr/local/bin/mytool", true);
      });
    } finally {
      confirmSpy.mockRestore();
      openSpy.mockRestore();
    }
  });
});
