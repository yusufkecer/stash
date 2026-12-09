import type { ReactNode } from "react";
import { Square, SquareCheck } from "lucide-react";

import type { NoteSummary, PreviewLine } from "@/lib/types";

interface NoteCardPreviewProps {
  note: NoteSummary;
  /** Shown for a note without any text */
  emptyLabel: string;
  colors: { text: string; muted: string; accent: string; codeBg: string };
}

/** The tab a card previews: the active one if it has text, otherwise the first that does. */
function previewTab(note: NoteSummary) {
  const active = note.tabs.find((tab) => tab.id === note.active_tab_id) ?? note.tabs[0];
  if (active?.plain_text.trim()) return active;
  return note.tabs.find((tab) => tab.plain_text.trim()) ?? null;
}

/**
 * The start of a note on its Hub card, drawn the way it looks in the note: headings,
 * list items, checklist items (done ones struck through) and code in a mono block. The
 * bottom fades out instead of cutting a line in half.
 */
export function NoteCardPreview({ note, emptyLabel, colors }: NoteCardPreviewProps) {
  const tab = previewTab(note);
  const lines = tab?.preview ?? [];

  let body: ReactNode;
  if (!tab) {
    body = <p className="italic">{emptyLabel}</p>;
  } else if (lines.length === 0) {
    // An older backend sends no preview: plain text, line breaks kept
    body = <p className="whitespace-pre-wrap">{tab.plain_text.trim()}</p>;
  } else {
    body = groupCode(lines).map((group, index) =>
      Array.isArray(group) ? (
        <div
          key={index}
          data-preview-kind="code"
          className="my-0.5 overflow-hidden rounded-md px-2 py-1 font-mono text-[10.5px] leading-snug"
          style={{ backgroundColor: colors.codeBg, color: colors.text }}
        >
          {group.map((line, i) => (
            <div key={i} className="truncate whitespace-pre">
              {line.text || " "}
            </div>
          ))}
        </div>
      ) : (
        <PreviewRow key={index} line={group} colors={colors} />
      )
    );
  }

  return (
    <div
      data-testid="note-card-preview"
      className="fade-bottom min-h-0 flex-1 overflow-hidden text-xs leading-relaxed"
      style={{ color: colors.muted }}
    >
      {body}
    </div>
  );
}

/** Consecutive code lines become one block */
function groupCode(lines: PreviewLine[]): (PreviewLine | PreviewLine[])[] {
  const groups: (PreviewLine | PreviewLine[])[] = [];
  for (const line of lines) {
    const last = groups[groups.length - 1];
    if (line.kind === "code" && Array.isArray(last)) last.push(line);
    else groups.push(line.kind === "code" ? [line] : line);
  }
  return groups;
}

function PreviewRow({
  line,
  colors,
}: {
  line: PreviewLine;
  colors: NoteCardPreviewProps["colors"];
}) {
  switch (line.kind) {
    case "heading":
      return (
        <div data-preview-kind="heading" className="truncate text-[12px] font-semibold" style={{ color: colors.text }}>
          {line.text}
        </div>
      );
    case "bullet":
      return (
        <div data-preview-kind="bullet" className="flex min-w-0 gap-1.5">
          <span aria-hidden style={{ color: colors.accent }}>
            •
          </span>
          <span className="truncate">{line.text}</span>
        </div>
      );
    case "task":
      return (
        <div data-preview-kind="task" data-checked={line.checked} className="flex min-w-0 items-center gap-1.5">
          {line.checked ? (
            <SquareCheck size={12} className="shrink-0" style={{ color: colors.accent }} aria-label="✓" />
          ) : (
            <Square size={12} className="shrink-0" aria-hidden />
          )}
          <span className={`truncate ${line.checked ? "line-through opacity-60" : ""}`}>{line.text}</span>
        </div>
      );
    default:
      return (
        <p data-preview-kind="text" className="line-clamp-2">
          {line.text}
        </p>
      );
  }
}
