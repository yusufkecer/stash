let copying = false;

/**
 * True while a copy moves the focus to a hidden textarea and back. The blur that causes is
 * not the user leaving, so the editor keeps what it shows as it was.
 */
export function isCopyingText(): boolean {
  return copying;
}

/** Copies through a hidden textarea, then gives focus back to whatever had it. */
function copyWithTextarea(text: string): void {
  const previous = document.activeElement as HTMLElement | null;
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  copying = true;
  let ok = false;
  try {
    document.body.appendChild(ta);
    ta.focus({ preventScroll: true });
    ta.select();
    ok = document.execCommand("copy");
  } finally {
    // Never leave the value in the page, even when the copy throws
    ta.remove();
    previous?.focus?.({ preventScroll: true });
    copying = false;
  }
  if (!ok) throw new Error("The clipboard refused the text.");
}

/**
 * Puts text on the clipboard. Falls back to a hidden textarea where the async API is
 * missing or refuses to write (a page without clipboard permission).
 */
export async function copyText(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch {
      // Fall through to the textarea
    }
  }
  copyWithTextarea(text);
}
