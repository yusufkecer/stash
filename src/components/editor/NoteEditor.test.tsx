import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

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
    const writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: writeTextMock },
      configurable: true,
    });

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
    fireEvent.mouseDown(screen.getByTitle("İçeriği Kopyala"));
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
  });
});
