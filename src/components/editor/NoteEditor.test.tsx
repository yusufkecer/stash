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
});
