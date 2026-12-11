import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { SECRET_MASK } from "@/lib/copyable";
import { getTheme } from "@/lib/themes";
import {
  CopyableExtension,
  findCopyableRanges,
  maskedPlainText,
} from "./CopyableExtension";
import { NoteEditor } from "./NoteEditor";
import { sanitizePastedHtml } from "./NoteEditor";

function mockClipboard() {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText },
    configurable: true,
  });
  return writeText;
}

function renderNote(html: string, props: Partial<Parameters<typeof NoteEditor>[0]> = {}) {
  return render(
    <NoteEditor
      tabId="t1"
      initialContent={html}
      theme={getTheme("pearl")}
      fontScale={1}
      isLocked={false}
      showFormatBar={true}
      onChange={vi.fn()}
      {...props}
    />
  );
}

const SECRET_NOTE =
  '<p>Kullanıcı <span data-type="copyable">yusuf</span></p>' +
  '<p>Şifre <span data-type="copyable" data-secret="true">hunter2</span></p>';

describe("copyable values in the editor", () => {
  let editor: Editor | null = null;
  afterEach(() => {
    editor?.destroy();
    editor = null;
  });

  function headless(content: string) {
    editor = new Editor({ extensions: [StarterKit, CopyableExtension], content });
    return editor;
  }

  it("turns a selection into a copyable value, then a secret one, then plain text again", () => {
    const ed = headless("<p>pin 1234</p>");
    // "1234" sits at positions 5..9 inside the paragraph
    ed.commands.setTextSelection({ from: 5, to: 9 });

    ed.commands.toggleCopyable();
    expect(ed.getHTML()).toBe('<p>pin <span data-type="copyable">1234</span></p>');

    ed.commands.toggleSecret();
    expect(ed.getHTML()).toBe(
      '<p>pin <span data-type="copyable" data-secret="true">1234</span></p>'
    );

    ed.commands.toggleSecret();
    expect(ed.getHTML()).toBe("<p>pin 1234</p>");
  });

  it("finds one range per value, also when part of it is bold", () => {
    const ed = headless(
      '<p><span data-type="copyable">ab<strong>cd</strong></span> x <span data-type="copyable" data-secret="true">s</span></p>'
    );
    const ranges = findCopyableRanges(ed.state.doc);
    expect(ranges.map((r) => [ed.state.doc.textBetween(r.from, r.to), r.secret])).toEqual([
      ["abcd", false],
      ["s", true],
    ]);
  });

  /** Types like a keyboard does: through handleTextInput, then the plain insert. */
  function typeText(ed: Editor, text: string) {
    const { view } = ed;
    for (const ch of text) {
      const { from, to } = view.state.selection;
      const insert = () => view.state.tr.insertText(ch, from, to);
      const handled = view.someProp("handleTextInput", (f) => f(view, from, to, ch, insert));
      if (!handled) view.dispatch(insert());
    }
  }

  it("keeps what is typed after the shortcut on an empty caret inside the value", () => {
    const ed = headless("<p>pin</p>");
    ed.commands.setTextSelection(4);
    ed.commands.toggleSecret();
    typeText(ed, "hunter2");
    expect(ed.getHTML()).toBe(
      '<p>pin<span data-type="copyable" data-secret="true">hunter2</span></p>'
    );
    // Shown while it is typed: the caret sits at its end
    ed.view.dispatch(ed.state.tr.setMeta("focus", {}));
    expect(ed.view.dom.querySelector(".stash-secret-revealed")?.textContent).toBe("hunter2");

    // Pressed again, the value ends: what follows is plain text
    ed.commands.toggleSecret();
    typeText(ed, " ok");
    expect(ed.getHTML()).toBe(
      '<p>pin<span data-type="copyable" data-secret="true">hunter2</span> ok</p>'
    );
  });

  it("stops adding to a value once the caret moves away", () => {
    const ed = headless("<p>a b</p>");
    ed.commands.setTextSelection(4);
    ed.commands.toggleCopyable();
    typeText(ed, "xy");
    ed.commands.setTextSelection(2);
    ed.commands.setTextSelection(6);
    typeText(ed, "z");
    expect(ed.getHTML()).toBe('<p>a b<span data-type="copyable">xy</span>z</p>');
  });

  it("shows a one-character secret while the caret is right after it", () => {
    const ed = headless('<p>Pin <span data-type="copyable" data-secret="true">7</span></p>');
    ed.view.dispatch(ed.state.tr.setMeta("focus", {}));
    ed.commands.setTextSelection(6);
    expect(ed.view.dom.querySelector(".stash-secret-revealed")?.textContent).toBe("7");
    ed.commands.setTextSelection(5);
    expect(ed.view.dom.querySelector(".stash-secret-revealed")).toBeNull();
  });

  it("keeps a value with a line break in it as one value", async () => {
    const writeText = mockClipboard();
    const ed = headless(
      '<p>Kod <span data-type="copyable" data-secret="true">satır1<br>satır2</span></p>'
    );
    const ranges = findCopyableRanges(ed.state.doc);
    expect(ranges).toHaveLength(1);
    expect(maskedPlainText(ed)).toBe(`Kod ${SECRET_MASK}`);

    const buttons = ed.view.dom.querySelectorAll<HTMLButtonElement>(".stash-copyable-copy");
    expect(buttons).toHaveLength(1);
    fireEvent.click(buttons[0]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("satır1\nsatır2"));
  });

  it("shows a secret while the caret is inside it, not when it only sits beside it", () => {
    // "Şifre " is 6 characters, so the value runs from 7 to 14, the end of the line
    const ed = headless('<p>Şifre <span data-type="copyable" data-secret="true">hunter2</span></p>');
    ed.view.dispatch(ed.state.tr.setMeta("focus", {}));
    const revealed = () => ed.view.dom.querySelector(".stash-secret-revealed");

    ed.commands.setTextSelection(14);
    expect(revealed()).toBeNull();
    ed.commands.setTextSelection(7);
    expect(revealed()).toBeNull();
    ed.commands.setTextSelection(10);
    expect(revealed()?.textContent).toBe("hunter2");
    ed.commands.setTextSelection({ from: 8, to: 12 });
    expect(revealed()).not.toBeNull();
  });

  it("masks secret values in the plain text that is stored, searched and previewed", () => {
    const ed = headless(SECRET_NOTE);
    expect(maskedPlainText(ed)).toBe(`Kullanıcı yusuf\nŞifre ${SECRET_MASK}`);
    // The stored HTML still holds the value
    expect(ed.getHTML()).toContain("hunter2");
  });

  it("copies a value with its own button, a secret one too, also in a locked note", async () => {
    const writeText = mockClipboard();
    renderNote(SECRET_NOTE, { isLocked: true });

    const buttons = await screen.findAllByTitle("Değeri Kopyala");
    expect(buttons).toHaveLength(2);

    fireEvent.click(buttons[0]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("yusuf"));

    fireEvent.click(buttons[1]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("hunter2"));
    // The button shows it worked
    await waitFor(() => expect(buttons[1]).toHaveClass("is-copied"));
  });

  it("shows a secret value with the eye button and hides it again on a click elsewhere", async () => {
    const { container } = renderNote(SECRET_NOTE);
    expect(container.querySelector(".stash-secret-revealed")).toBeNull();

    fireEvent.click(await screen.findByTitle("Göster"));
    await waitFor(() => {
      expect(container.querySelector(".stash-secret-revealed")?.textContent).toBe("hunter2");
      expect(screen.getByTitle("Gizle")).toHaveAttribute("aria-pressed", "true");
    });

    fireEvent.mouseDown(document.body);
    await waitFor(() => {
      expect(container.querySelector(".stash-secret-revealed")).toBeNull();
    });
  });

  it("keeps a shown secret shown when the copy goes through the textarea fallback", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });

    const { container } = renderNote(SECRET_NOTE);
    const editorDom = container.querySelector<HTMLElement>(".ProseMirror")!;
    editorDom.focus();
    fireEvent.click(await screen.findByTitle("Göster"));
    await waitFor(() =>
      expect(container.querySelector(".stash-secret-revealed")?.textContent).toBe("hunter2")
    );

    const [, secretCopy] = screen.getAllByTitle("Değeri Kopyala");
    fireEvent.click(secretCopy);
    await waitFor(() => expect(execCommand).toHaveBeenCalledWith("copy"));
    await waitFor(() => expect(secretCopy).toHaveClass("is-copied"));
    expect(container.querySelector(".stash-secret-revealed")?.textContent).toBe("hunter2");
    // The focus came back to the editor
    expect(document.activeElement).toBe(editorDom);
  });

  it("keeps the keyboard focus on the eye button when it shows and hides a value", async () => {
    renderNote(SECRET_NOTE);
    const eye = await screen.findByTitle("Göster");
    eye.focus();
    fireEvent.click(eye);
    await waitFor(() => expect(eye).toHaveAttribute("aria-pressed", "true"));
    expect(eye.isConnected).toBe(true);
    expect(eye).toHaveAttribute("title", "Gizle");
    expect(document.activeElement).toBe(eye);

    fireEvent.click(eye);
    await waitFor(() => expect(eye).toHaveAttribute("aria-pressed", "false"));
    expect(document.activeElement).toBe(eye);
  });

  it("never leaves the copied value in the page when the fallback copy throws", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const execCommand = vi.fn(() => {
      throw new Error("blocked");
    });
    Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
    const error = vi.spyOn(console, "error").mockImplementation(() => {});

    renderNote(SECRET_NOTE);
    const [, secretCopy] = await screen.findAllByTitle("Değeri Kopyala");
    fireEvent.click(secretCopy);
    await waitFor(() => expect(error).toHaveBeenCalled());
    expect(document.querySelector("textarea")).toBeNull();
    error.mockRestore();
  });

  it("keeps secret values masked in Copy Content and out of in-note search", async () => {
    const writeText = mockClipboard();
    const { container } = renderNote(SECRET_NOTE, {
      noteTitle: "Wi-Fi",
      isSearchOpen: true,
    });

    fireEvent.mouseDown(screen.getByTitle("İçeriği Kopyala"));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith(
        `Wi-Fi\n\nKullanıcı yusuf\nŞifre ${SECRET_MASK}`
      )
    );

    const search = container.querySelector<HTMLInputElement>("input[type='text']")!;
    fireEvent.change(search, { target: { value: "hunter" } });
    await waitFor(() => expect(search.value).toBe("hunter"));
    expect(container.querySelector(".stash-search-match, .stash-search-active")).toBeNull();

    fireEvent.change(search, { target: { value: "yusuf" } });
    await waitFor(() =>
      expect(container.querySelector(".stash-search-active")?.textContent).toBe("yusuf")
    );
  });

  it("marks the toolbar buttons for the value under the caret", async () => {
    renderNote("<p>pin 1234</p>");
    const copyableBtn = screen.getByTitle("Kopyalanabilir Değer (Ctrl+Alt+C)");
    const secretBtn = screen.getByTitle("Gizli Değer (Ctrl+Alt+S)");
    expect(copyableBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.mouseDown(secretBtn);
    await waitFor(() => expect(secretBtn).toHaveAttribute("aria-pressed", "true"));
    expect(copyableBtn).toHaveAttribute("aria-pressed", "false");
  });

  it("copies only the text a pasted value shows: no hidden payload rides along", () => {
    const pasted = '<span data-type="copyable" data-secret="true">shown</span>';
    // Pasted copyable spans are kept: their button copies the visible text, nothing else
    expect(sanitizePastedHtml(pasted)).toBe(pasted);
    const ed = headless(`<p>${pasted}</p>`);
    const [range] = findCopyableRanges(ed.state.doc);
    expect(ed.state.doc.textBetween(range.from, range.to)).toBe("shown");
  });
});
