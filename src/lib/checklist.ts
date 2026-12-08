import type { NoteRecord } from "./types";

export interface ChecklistProgress {
  done: number;
  total: number;
}

const TASK_ITEM_LI_RE = /<li\b[^>]*data-type=["']taskItem["'][^>]*>/gi;
const CHECKED_ATTR_RE = /\bdata-checked=["'](true|false)["']/i;

/**
 * Counts completed and total TipTap task items by matching actual `<li data-type="taskItem">`
 * tags so literal `data-checked="true"` text inside code blocks is ignored.
 */
export function countChecklistProgress(html: string): ChecklistProgress {
  if (!html || !html.includes("taskItem")) {
    return { done: 0, total: 0 };
  }
  let done = 0;
  let total = 0;
  for (const match of html.matchAll(TASK_ITEM_LI_RE)) {
    const tag = match[0];
    const checked = CHECKED_ATTR_RE.exec(tag);
    if (!checked) continue;
    total++;
    if (checked[1].toLowerCase() === "true") {
      done++;
    }
  }
  return { done, total };
}

/** Aggregates checklist progress across all tabs of a note. */
export function countNoteChecklistProgress(note: NoteRecord): ChecklistProgress {
  let done = 0;
  let total = 0;
  for (const tab of note.tabs) {
    const p = countChecklistProgress(tab.content);
    done += p.done;
    total += p.total;
  }
  return { done, total };
}
