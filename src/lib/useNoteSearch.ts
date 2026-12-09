import { useEffect, useState } from "react";

import { stashApi } from "./tauri";

/**
 * Debounced backend full-text search. Returns the matching note ids for the current query,
 * or `null` while there is no query or the first answer for it has not arrived yet
 * (callers keep their quick local filter for that moment). `refreshKey` re-runs the
 * search when the notes change.
 */
export function useNoteSearch(query: string, refreshKey: unknown): Set<string> | null {
  const [result, setResult] = useState<{ query: string; ids: Set<string> } | null>(null);
  const trimmed = query.trim().replace(/^#+/, "").trim();

  useEffect(() => {
    if (!trimmed) {
      setResult(null);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      stashApi
        .searchNotes(trimmed)
        .then((ids) => {
          if (active) setResult({ query: trimmed, ids: new Set(ids) });
        })
        .catch(() => {
          if (active) setResult(null);
        });
    }, 120);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [trimmed, refreshKey]);

  return result && result.query === trimmed ? result.ids : null;
}
