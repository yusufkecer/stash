import { isSecretSpanAttrs, SECRET_MASK } from "./copyable";
import type { PreviewLine, PreviewLineKind } from "./types";

/** At most this many lines are kept: a Hub card shows only the start of a note. */
export const PREVIEW_MAX_LINES = 6;
/** Each line is cut to this many characters. */
export const PREVIEW_MAX_LINE_CHARS = 140;

/** Elements that end the current line and start the next one. */
const BREAKING = new Set(["ul", "ol", "blockquote", "hr", "table", "tr", "pre"]);
const HEADINGS = new Set(["h1", "h2", "h3", "h4", "h5", "h6"]);

const NAMED_ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
};

function decodeEntities(text: string): string {
  if (!text.includes("&")) return text;
  return text.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, body: string) => {
    if (body[0] === "#") {
      const code =
        body[1] === "x" || body[1] === "X" ? parseInt(body.slice(2), 16) : parseInt(body.slice(1), 10);
      return Number.isFinite(code) && code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
    }
    return NAMED_ENTITIES[body.toLowerCase()] ?? whole;
  });
}

function cut(text: string): string {
  // UTF-16 length is never below the code point count, so a short string needs no split
  if (text.length <= PREVIEW_MAX_LINE_CHARS) return text;
  const chars = Array.from(text);
  return chars.length > PREVIEW_MAX_LINE_CHARS ? chars.slice(0, PREVIEW_MAX_LINE_CHARS).join("") : text;
}

/** Reads `data-checked="true"` from a task item's opening tag. */
function taskChecked(attrs: string): boolean | null {
  if (!/\bdata-type\s*=\s*["']taskItem["']/i.test(attrs)) return null;
  return /\bdata-checked\s*=\s*["']true["']/i.test(attrs);
}

/**
 * Builds the first few lines of a note from its editor HTML, keeping what each line is
 * (heading, paragraph, list item, checklist item and whether it is done, code), so the
 * Hub can draw them. Mirrors `build_note_preview` in `src-tauri/src/models/mod.rs`.
 */
export function buildNotePreview(html: string): PreviewLine[] {
  const lines: PreviewLine[] = [];
  if (!html) return lines;

  let kind: PreviewLineKind = "text";
  let checked = false;
  let buf = "";
  let code: string | null = null;

  const full = () => lines.length >= PREVIEW_MAX_LINES;
  const flush = () => {
    if (buf.trim() && !full()) {
      const text = buf.replace(/\s+/g, " ").trim();
      lines.push({ kind, text: cut(text), checked: kind === "task" ? checked : false });
    }
    buf = "";
    kind = "text";
    checked = false;
  };
  const flushCode = (block: string) => {
    const codeLines = block.replace(/\t/g, "  ").split("\n");
    while (codeLines.length && !codeLines[codeLines.length - 1].trim()) codeLines.pop();
    while (codeLines.length && !codeLines[0].trim()) codeLines.shift();
    for (const line of codeLines) {
      if (full()) break;
      lines.push({ kind: "code", text: cut(line.trimEnd()), checked: false });
    }
  };

  // Inside a secret value: how many spans are open, its own included. Its text is left out
  let secretDepth = 0;

  let i = 0;
  while (i < html.length && !full()) {
    const lt = html.indexOf("<", i);
    const textEnd = lt === -1 ? html.length : lt;
    if (textEnd > i && secretDepth === 0) {
      const text = decodeEntities(html.slice(i, textEnd));
      if (code !== null) code += text;
      else buf += text;
    }
    if (lt === -1) break;

    // Find the end of the tag, skipping `>` inside quoted attribute values
    let j = lt + 1;
    let quote = "";
    while (j < html.length) {
      const ch = html[j];
      if (quote) {
        if (ch === quote) quote = "";
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (ch === ">") {
        break;
      }
      j++;
    }
    if (j >= html.length) break;

    const raw = html.slice(lt + 1, j);
    i = j + 1;
    const closing = raw.startsWith("/");
    const nameMatch = /^\/?\s*([a-zA-Z][a-zA-Z0-9]*)/.exec(raw);
    if (!nameMatch) continue;
    const name = nameMatch[1].toLowerCase();
    const attrs = raw.slice(nameMatch[0].length);

    if (name === "span") {
      if (closing) {
        if (secretDepth > 0) secretDepth--;
      } else if (secretDepth > 0) {
        secretDepth++;
      } else if (isSecretSpanAttrs(attrs)) {
        buf += SECRET_MASK;
        secretDepth = 1;
      }
    }

    if (code !== null) {
      if (closing && name === "pre") {
        flushCode(code);
        code = null;
      } else if (name === "br") {
        code += "\n";
      }
      continue;
    }

    if (name === "br") {
      buf += " ";
    } else if (name === "pre" && !closing) {
      flush();
      code = "";
    } else if (BREAKING.has(name)) {
      flush();
    } else if (HEADINGS.has(name)) {
      flush();
      if (!closing) kind = "heading";
    } else if (name === "li") {
      flush();
      if (!closing) {
        const task = taskChecked(attrs);
        kind = task === null ? "bullet" : "task";
        checked = task ?? false;
      }
    } else if (name === "p") {
      // The first paragraph of a list item belongs to the item; later ones are their own lines
      if (closing || buf.trim()) flush();
    }
  }
  if (code !== null) flushCode(code);
  flush();
  return lines;
}
