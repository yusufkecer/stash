import { useEffect, useMemo, useRef, useState } from "react";
import { Hash, Plus, X } from "lucide-react";

import { foldForMatch, getMessages, type AppLocale } from "@/lib/i18n";
import { normalizeTagClient } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";

interface NoteTagsBarProps {
  theme: NoteTheme;
  locale?: AppLocale;
  tags: string[];
  suggestions: string[];
  isLocked: boolean;
  isAdding: boolean;
  onStartAdding: () => void;
  onStopAdding: () => void;
  onUpdateTags: (nextTags: string[]) => void;
}

export function NoteTagsBar({
  theme,
  locale = "tr",
  tags,
  suggestions,
  isLocked,
  isAdding,
  onStartAdding,
  onStopAdding,
  onUpdateTags,
}: NoteTagsBarProps) {
  const t = getMessages(locale);
  const [draft, setDraft] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (isAdding) {
      inputRef.current?.focus();
    } else {
      setDraft("");
    }
  }, [isAdding]);

  const filteredSuggestions = useMemo(() => {
    const q = foldForMatch(draft.trim().replace(/^#+/, "").trim());
    const existingFolded = new Set(tags.map(foldForMatch));
    return suggestions
      .filter((s) => !existingFolded.has(foldForMatch(s)))
      .filter((s) => (!q ? true : foldForMatch(s).includes(q)))
      .slice(0, 5);
  }, [suggestions, tags, draft]);

  if (tags.length === 0 && !isAdding) {
    return null;
  }

  const addTag = (raw: string) => {
    const cleaned = normalizeTagClient(raw, locale);
    const cleanedFold = foldForMatch(cleaned);
    if (
      !cleaned ||
      Array.from(cleaned).length > 28 ||
      tags.some((existing) => foldForMatch(existing) === cleanedFold) ||
      tags.length >= 10
    ) {
      setDraft("");
      return;
    }
    onUpdateTags([...tags, cleaned]);
    setDraft("");
  };

  const removeTag = (target: string) => {
    onUpdateTags(tags.filter((t) => t !== target));
  };

  return (
    <div className="mt-1.5 flex shrink-0 flex-wrap items-center gap-1 select-none">
      {tags.map((tag) => (
        <span
          key={tag}
          className="group inline-flex items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[10.5px] font-medium"
          style={{
            backgroundColor: theme.hoverBg,
            color: theme.muted,
            border: `1px solid ${theme.border}`,
          }}
        >
          <Hash size={9} style={{ color: theme.accent }} />
          <span>{tag}</span>
          {!isLocked && (
            <button
              type="button"
              onClick={() => removeTag(tag)}
              title={t.removeTagTooltip(tag)}
              className="ml-0.5 cursor-pointer opacity-60 transition-opacity hover:opacity-100"
            >
              <X size={9} />
            </button>
          )}
        </span>
      ))}

      {!isLocked && !isAdding && tags.length < 10 && (
        <button
          type="button"
          onClick={onStartAdding}
          title={locale === "en" ? "Add new tag" : "Etiket ekle"}
          className="inline-flex h-5 cursor-pointer items-center gap-0.5 rounded-md px-1.5 text-[10.5px] opacity-60 transition-opacity hover:opacity-100"
          style={{ color: theme.muted }}
        >
          <Plus size={10} />
          {t.tagButtonLabel}
        </button>
      )}

      {!isLocked && isAdding && (
        <div className="relative inline-flex items-center">
          <div
            className="inline-flex items-center gap-0.5 rounded-md px-1.5 py-0.5"
            style={{
              backgroundColor: theme.hoverBg,
              border: `1px solid ${theme.accent}`,
            }}
          >
            <Hash size={9} style={{ color: theme.accent }} />
            <input
              ref={inputRef}
              type="text"
              value={draft}
              maxLength={28}
              placeholder={t.tagInputPlaceholder}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === ",") {
                  e.preventDefault();
                  if (draft.trim()) {
                    addTag(draft);
                  } else {
                    onStopAdding();
                  }
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  onStopAdding();
                } else if (e.key === "Backspace" && !draft && tags.length > 0) {
                  removeTag(tags[tags.length - 1]);
                }
              }}
              onBlur={() => {
                if (draft.trim()) addTag(draft);
                onStopAdding();
              }}
              className="w-20 bg-transparent text-[11px] outline-none placeholder:opacity-50"
              style={{ color: theme.text }}
            />
          </div>

          {filteredSuggestions.length > 0 && (
            <div
              className="absolute bottom-6 left-0 z-40 flex flex-wrap gap-1 rounded-lg p-1.5 shadow-lg"
              style={{
                backgroundColor: theme.popoverBg,
                border: `1px solid ${theme.border}`,
                minWidth: "130px",
              }}
            >
              {filteredSuggestions.map((sug) => (
                <button
                  key={sug}
                  type="button"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    addTag(sug);
                  }}
                  className="inline-flex cursor-pointer items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[10.5px] font-medium transition-colors"
                  style={{
                    backgroundColor: theme.hoverBg,
                    color: theme.text,
                  }}
                >
                  <Hash size={9} style={{ color: theme.accent }} />
                  {sug}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
