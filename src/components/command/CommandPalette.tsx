import { useEffect, useMemo, useRef, useState } from "react";
import {
  ClipboardPaste,
  FilePlus2,
  FolderArchive,
  Globe,
  Hash,
  LayoutGrid,
  Plus,
  Search,
  Sparkles,
  StickyNote,
} from "lucide-react";

import { foldForMatch, getMessages, type AppLocale } from "@/lib/i18n";
import { globalClipboardShortcutLabel, primaryShortcut } from "@/lib/platform";
import { stashApi } from "@/lib/tauri";
import { useNoteSearch } from "@/lib/useNoteSearch";
import { getNoteTemplates, type NoteTemplate } from "@/lib/templates";
import { getTheme, type NoteTheme } from "@/lib/themes";
import type { NoteSummary } from "@/lib/types";

export interface PaletteCustomAction {
  id: string;
  label: string;
  hint?: string;
  keywords?: string;
  run: () => void | Promise<void>;
}

interface CommandPaletteProps {
  open: boolean;
  theme: NoteTheme;
  locale?: AppLocale;
  onChangeLocale?: (next: AppLocale) => void | Promise<void>;
  currentNoteId?: string;
  extraActions?: PaletteCustomAction[];
  onNoteCreated?: () => void;
  onClose: () => void;
}

interface PaletteEntry {
  id: string;
  group: string;
  label: string;
  subtitle?: string;
  dotColor?: string;
  tags?: string[];
  icon:
    | "new"
    | "clipboard"
    | "hub"
    | "backup"
    | "lang"
    | "action"
    | "template"
    | "note";
  run: () => void | Promise<void>;
}

export function CommandPalette({
  open,
  theme,
  locale = "tr",
  onChangeLocale,
  currentNoteId,
  extraActions = [],
  onNoteCreated,
  onClose,
}: CommandPaletteProps) {
  const t = getMessages(locale);
  const [query, setQuery] = useState("");
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  // Notes are matched by the backend full-text search; templates/actions stay local
  const searchHits = useNoteSearch(query, notes);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (!open) return;
    const onGlobalKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onGlobalKey);
    return () => window.removeEventListener("keydown", onGlobalKey);
  }, [open, onClose]);

  useEffect(() => {
    if (!open) return;
    itemRefs.current[selectedIdx]?.scrollIntoView?.({ block: "nearest" });
  }, [open, selectedIdx]);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setSelectedIdx(0);
    let active = true;
    stashApi
      .listNoteSummaries()
      .then((all) => {
        if (!active) return;
        setNotes(all.filter((n) => !n.deleted_at));
      })
      .catch(() => {});

    requestAnimationFrame(() => {
      inputRef.current?.focus();
    });
    return () => {
      active = false;
    };
  }, [open]);

  const entries = useMemo<PaletteEntry[]>(() => {
    const q = foldForMatch(query.trim().replace(/^#+/, ""));
    const items: PaletteEntry[] = [];
    const templates = getNoteTemplates(locale);

    const matches = (...fields: Array<string | undefined>) => {
      if (!q) return true;
      return fields.some((f) => f && foldForMatch(f).includes(q));
    };

    for (const act of extraActions) {
      if (matches(act.label, act.hint, act.keywords)) {
        items.push({
          id: `custom-${act.id}`,
          group: t.groupActions,
          label: act.label,
          subtitle: act.hint,
          icon: "action",
          run: act.run,
        });
      }
    }

    const newNoteShortcut = primaryShortcut("N");
    if (
      matches(
        t.actNewBlankNote,
        "yeni not",
        "new note",
        "ctrl+n",
        "cmd+n",
        "⌘n",
        newNoteShortcut
      )
    ) {
      items.push({
        id: "act-new-note",
        group: t.groupActions,
        label: t.actNewBlankNote,
        subtitle: newNoteShortcut,
        icon: "new",
        run: async () => {
          await stashApi.createNote();
          onNoteCreated?.();
        },
      });
    }

    const clipboardShortcut = globalClipboardShortcutLabel();
    if (
      matches(
        t.actClipboardNote,
        "clipboard",
        "pano",
        "paste",
        "alt+shift+v",
        "ctrl+opt+v",
        "⌃⌥v",
        clipboardShortcut
      )
    ) {
      items.push({
        id: "act-clip-note",
        group: t.groupActions,
        label: t.actClipboardNote,
        subtitle: clipboardShortcut,
        icon: "clipboard",
        run: async () => {
          await stashApi.captureClipboardNote();
          onNoteCreated?.();
        },
      });
    }

    if (
      currentNoteId &&
      matches(t.actOpenHub, "hub", "arşiv", "archive", "manager")
    ) {
      items.push({
        id: "act-open-hub",
        group: t.groupActions,
        label: t.actOpenHub,
        icon: "hub",
        run: () => stashApi.openHub(),
      });
    }

    if (matches(t.actOpenBackups, "backup", "yedek", "daily")) {
      items.push({
        id: "act-open-backups",
        group: t.groupActions,
        label: t.actOpenBackups,
        subtitle: t.last7Days,
        icon: "backup",
        run: () => void stashApi.openBackupsFolder(),
      });
    }

    if (
      onChangeLocale &&
      matches(t.actSwitchLanguage, "dil", "language", "english", "türkçe", "en", "tr")
    ) {
      items.push({
        id: "act-switch-locale",
        group: t.groupActions,
        label: t.actSwitchLanguage,
        subtitle: locale === "tr" ? "TR → EN" : "EN → TR",
        icon: "lang",
        run: () => onChangeLocale(locale === "tr" ? "en" : "tr"),
      });
    }

    for (const tpl of templates) {
      if (
        matches(
          tpl.name,
          tpl.description,
          "şablon",
          "template",
          ...tpl.tags
        )
      ) {
        const template: NoteTemplate = tpl;
        items.push({
          id: `tpl-${template.id}`,
          group: t.groupTemplates,
          label: template.name,
          subtitle: template.description,
          dotColor: getTheme(template.color).accent,
          tags: template.tags,
          icon: "template",
          run: async () => {
            await stashApi.createNote(template.build());
            onNoteCreated?.();
          },
        });
      }
    }

    for (const note of notes) {
      if (note.id === currentNoteId) continue;
      const titleText = note.title.trim() || t.untitledNote;
      const snippet = note.tabs.map((tab) => tab.plain_text).join(" ");
      const isMatch = searchHits
        ? searchHits.has(note.id)
        : matches(titleText, snippet, ...(note.tags ?? []));
      if (isMatch) {
        items.push({
          id: `note-${note.id}`,
          group: t.groupNotes,
          label: titleText,
          subtitle: note.is_archived ? t.inArchive : undefined,
          dotColor: getTheme(note.color).accent,
          tags: note.tags,
          icon: "note",
          run: () => void stashApi.openNote(note.id),
        });
      }
    }

    return items.slice(0, 14);
  }, [
    query,
    notes,
    searchHits,
    currentNoteId,
    extraActions,
    onNoteCreated,
    locale,
    onChangeLocale,
    t,
  ]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query, entries.length]);

  if (!open) return null;

  const executeEntry = (entry: PaletteEntry | undefined) => {
    if (!entry) return;
    onClose();
    void entry.run();
  };

  const renderIcon = (entry: PaletteEntry) => {
    if (entry.icon === "note" || entry.icon === "template") {
      return entry.icon === "template" ? (
        <FilePlus2 size={13} style={{ color: entry.dotColor ?? theme.accent }} />
      ) : (
        <span
          className="h-2.5 w-2.5 shrink-0 rounded-full"
          style={{ backgroundColor: entry.dotColor ?? theme.accent }}
        />
      );
    }
    if (entry.icon === "new")
      return <Plus size={13} style={{ color: theme.accent }} />;
    if (entry.icon === "clipboard")
      return <ClipboardPaste size={13} style={{ color: theme.accent }} />;
    if (entry.icon === "hub")
      return <LayoutGrid size={13} style={{ color: theme.accent }} />;
    if (entry.icon === "backup")
      return <FolderArchive size={13} style={{ color: theme.accent }} />;
    if (entry.icon === "lang")
      return <Globe size={13} style={{ color: theme.accent }} />;
    return <Sparkles size={13} style={{ color: theme.accent }} />;
  };

  let lastGroup = "";

  return (
    <div
      role="dialog"
      aria-label={t.paletteAriaLabel}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/35 px-3 pt-10"
    >
      <div
        className="flex max-h-[78%] w-full max-w-md flex-col overflow-hidden rounded-xl shadow-2xl"
        style={{
          backgroundColor: theme.popoverBg,
          border: `1px solid ${theme.border}`,
          color: theme.text,
          boxShadow: theme.isDark
            ? "0 20px 48px rgba(0,0,0,0.55)"
            : "0 16px 38px rgba(15,23,42,0.2)",
        }}
      >
        <div
          className="flex items-center gap-2 border-b px-3 py-2.5"
          style={{ borderColor: theme.border }}
        >
          <Search size={14} style={{ color: theme.muted }} />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIdx((i) =>
                  entries.length ? (i + 1) % entries.length : 0
                );
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIdx((i) =>
                  entries.length
                    ? (i - 1 + entries.length) % entries.length
                    : 0
                );
              } else if (e.key === "Enter") {
                e.preventDefault();
                executeEntry(entries[selectedIdx]);
              }
            }}
            placeholder={t.palettePlaceholder}
            className="min-w-0 flex-1 bg-transparent text-xs outline-none placeholder:opacity-50"
            style={{ color: theme.text }}
          />
          <kbd
            className="rounded px-1.5 py-0.5 text-[10px] font-medium"
            style={{
              backgroundColor: theme.hoverBg,
              color: theme.muted,
            }}
          >
            ESC
          </kbd>
        </div>

        <div className="stash-scroll overflow-y-auto p-1.5">
          {entries.length === 0 ? (
            <div
              className="flex flex-col items-center gap-1 py-6 text-center text-xs"
              style={{ color: theme.muted }}
            >
              <StickyNote size={18} className="opacity-40" />
              {t.paletteEmpty}
            </div>
          ) : (
            entries.map((entry, idx) => {
              const showHeader = entry.group !== lastGroup;
              lastGroup = entry.group;
              const isSelected = idx === selectedIdx;
              return (
                <div key={entry.id}>
                  {showHeader && (
                    <div
                      className="px-2 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wider first:pt-1"
                      style={{ color: theme.muted }}
                    >
                      {entry.group}
                    </div>
                  )}
                  <button
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    type="button"
                    onMouseEnter={() => setSelectedIdx(idx)}
                    onClick={() => executeEntry(entry)}
                    className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors"
                    style={{
                      backgroundColor: isSelected
                        ? theme.activeBg
                        : "transparent",
                      color: theme.text,
                    }}
                  >
                    <span className="flex min-w-0 flex-1 items-center gap-2">
                      {renderIcon(entry)}
                      <span className="truncate font-medium">
                        {entry.label}
                      </span>
                      {entry.tags && entry.tags.length > 0 && (
                        <span className="hidden items-center gap-1 sm:inline-flex">
                          {entry.tags.slice(0, 2).map((tag) => (
                            <span
                              key={tag}
                              className="inline-flex items-center gap-0.5 rounded px-1 text-[10px]"
                              style={{
                                backgroundColor: theme.hoverBg,
                                color: theme.muted,
                              }}
                            >
                              <Hash size={8} />
                              {tag}
                            </span>
                          ))}
                        </span>
                      )}
                    </span>
                    {entry.subtitle && (
                      <span
                        className={`max-w-[42%] truncate text-[10.5px] ${
                          entry.icon === "template" ? "hidden sm:inline" : ""
                        }`}
                        style={{ color: theme.muted }}
                      >
                        {entry.subtitle}
                      </span>
                    )}
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
