import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import type { NoteSummary, NoteTabSummary, PreviewLine } from "@/lib/types";
import { NoteCardPreview } from "./NoteCardPreview";

const colors = { text: "#111", muted: "#666", accent: "#d98a16", codeBg: "#eee" };
const L = (kind: PreviewLine["kind"], text: string, checked = false): PreviewLine => ({
  kind,
  text,
  checked,
});

function note(tabs: NoteTabSummary[], activeTabId = tabs[0]?.id ?? ""): NoteSummary {
  return {
    id: "n",
    title: "Not",
    color: "amber",
    is_archived: false,
    deleted_at: null,
    reminder_at: null,
    reminder_notified: false,
    active_tab_id: activeTabId,
    tab_count: tabs.length,
    tabs,
    checklist_done: 0,
    checklist_total: 0,
    created_at: "",
    updated_at: "",
    window: {} as NoteSummary["window"],
  };
}

function renderPreview(n: NoteSummary) {
  render(<NoteCardPreview note={n} emptyLabel="Boş not" colors={colors} />);
  return screen.getByTestId("note-card-preview");
}

describe("NoteCardPreview", () => {
  it("draws headings, text, bullets, checklist items and code the way the note does", () => {
    const box = renderPreview(
      note([
        {
          id: "t1",
          title: "Sayfa",
          plain_text: "x",
          preview: [
            L("heading", "Sürüm"),
            L("text", "Notlar"),
            L("bullet", "Madde"),
            L("task", "Bitti", true),
            L("task", "Açık"),
            L("code", "const a = 1;"),
            L("code", "  return a;"),
          ],
        },
      ])
    );

    expect(box.querySelector('[data-preview-kind="heading"]')).toHaveTextContent("Sürüm");
    expect(box.querySelector('[data-preview-kind="text"]')).toHaveTextContent("Notlar");
    expect(box.querySelector('[data-preview-kind="bullet"]')).toHaveTextContent("Madde");

    const [done, open] = Array.from(box.querySelectorAll('[data-preview-kind="task"]'));
    expect(done).toHaveAttribute("data-checked", "true");
    expect(screen.getByText("Bitti")).toHaveClass("line-through");
    expect(open).toHaveAttribute("data-checked", "false");
    expect(screen.getByText("Açık")).not.toHaveClass("line-through");

    // Consecutive code lines share one mono block, indentation kept
    const code = box.querySelectorAll('[data-preview-kind="code"]');
    expect(code).toHaveLength(1);
    expect(code[0]).toHaveClass("font-mono");
    expect(code[0].children).toHaveLength(2);
    expect(code[0].children[1].textContent).toBe("  return a;");
  });

  it("previews the active tab, or the first tab with text when that one is empty", () => {
    renderPreview(
      note(
        [
          { id: "t1", title: "1", plain_text: "Birinci", preview: [L("text", "Birinci")] },
          { id: "t2", title: "2", plain_text: "", preview: [] },
        ],
        "t2"
      )
    );
    expect(screen.getByText("Birinci")).toBeInTheDocument();
  });

  it("falls back to plain text with its line breaks when no preview was sent", () => {
    const box = renderPreview(note([{ id: "t1", title: "1", plain_text: "satır 1\nsatır 2" }]));
    expect(box.querySelector("p")).toHaveClass("whitespace-pre-wrap");
    expect(box.textContent).toBe("satır 1\nsatır 2");
  });

  it("says so for an empty note", () => {
    renderPreview(note([{ id: "t1", title: "1", plain_text: "  ", preview: [] }]));
    expect(screen.getByText("Boş not")).toBeInTheDocument();
  });

  it("fades out at the bottom instead of cutting a line", () => {
    const box = renderPreview(note([{ id: "t1", title: "1", plain_text: "a", preview: [L("text", "a")] }]));
    expect(box).toHaveClass("overflow-hidden", "fade-bottom");
  });
});
