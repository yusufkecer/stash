import { useEffect, useRef, useState } from "react";
import { Plus, X } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";
import { MAX_TABS_PER_NOTE, type NoteTab } from "@/lib/types";

interface NoteTabsBarProps {
  theme: NoteTheme;
  locale?: AppLocale;
  tabs: NoteTab[];
  activeTabId: string;
  isLocked: boolean;
  onSelectTab: (tabId: string) => void;
  onAddTab: () => void;
  onRenameTab: (tabId: string, title: string) => void;
  onDeleteTab: (tabId: string) => void;
}

export function NoteTabsBar({
  theme,
  locale = "tr",
  tabs,
  activeTabId,
  isLocked,
  onSelectTab,
  onAddTab,
  onRenameTab,
  onDeleteTab,
}: NoteTabsBarProps) {
  const t = getMessages(locale);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftTitle, setDraftTitle] = useState("");
  const stripRef = useRef<HTMLDivElement>(null);

  // A narrow note scrolls its tabs: the active one is always brought into view
  useEffect(() => {
    const strip = stripRef.current;
    if (!strip) return;
    const reveal = () => {
      const active = strip.querySelector<HTMLElement>('[data-active="true"]');
      active?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    };
    reveal();
    // Also when the note is resized narrower
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(reveal);
    observer.observe(strip);
    return () => observer.disconnect();
  }, [activeTabId, tabs.length]);

  if (tabs.length === 0) {
    return null;
  }

  const commitRename = () => {
    if (editingId && draftTitle.trim()) {
      onRenameTab(editingId, draftTitle.trim());
    }
    setEditingId(null);
  };

  return (
    <div
      className="flex h-7 shrink-0 items-center gap-1 border-b px-2.5 select-none"
      style={{
        borderColor: theme.border,
        backgroundColor: `rgba(${theme.headerRgb}, 0.3)`,
      }}
    >
      <div
        ref={stripRef}
        data-testid="note-tabs-strip"
        className="no-scrollbar flex min-w-0 flex-1 items-center gap-1 overflow-x-auto overscroll-x-none"
        onWheel={(e) => {
          if (e.ctrlKey || e.metaKey) return;
          // A vertical mouse wheel scrolls the tabs sideways without fighting horizontal trackpad swipes
          if (
            Math.abs(e.deltaY) > Math.abs(e.deltaX) &&
            e.currentTarget.scrollWidth > e.currentTarget.clientWidth
          ) {
            e.currentTarget.scrollLeft += e.deltaY;
          }
        }}
      >
      {tabs.map((tab) => {
        const active = tab.id === activeTabId;
        const isEditing = editingId === tab.id;

        return (
          <div
            key={tab.id}
            onClick={() => onSelectTab(tab.id)}
            onDoubleClick={() => {
              if (isLocked) return;
              setEditingId(tab.id);
              setDraftTitle(tab.title);
            }}
            data-active={active}
            className={`group relative flex h-5 min-w-[52px] cursor-pointer items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-colors ${
              isEditing ? "shrink-0" : "max-w-[110px] shrink"
            }`}
            style={{
              backgroundColor: active ? theme.activeBg : "transparent",
              color: active ? theme.text : theme.muted,
            }}
            title={t.tabRenameHint}
          >
            {isEditing ? (
              <input
                type="text"
                autoFocus
                value={draftTitle}
                onChange={(e) => setDraftTitle(e.target.value)}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitRename();
                  if (e.key === "Escape") setEditingId(null);
                }}
                onClick={(e) => e.stopPropagation()}
                className="w-16 bg-transparent text-[11px] outline-none"
                style={{ color: theme.text }}
              />
            ) : (
              <span className="truncate">{tab.title}</span>
            )}

            {!isLocked && !isEditing && tabs.length > 1 && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onDeleteTab(tab.id);
                }}
                title={t.closeTabTooltip}
                className="hidden h-3.5 w-3.5 shrink-0 cursor-pointer items-center justify-center rounded opacity-75 hover:bg-black/10 group-hover:flex"
              >
                <X size={10} />
              </button>
            )}
          </div>
        );
      })}

      </div>

      {!isLocked && tabs.length < MAX_TABS_PER_NOTE && (
        <button
          type="button"
          onClick={onAddTab}
          title={t.addPageTooltip}
          className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-md transition-colors"
          style={{ color: theme.muted }}
          onMouseEnter={(e) => {
            e.currentTarget.style.backgroundColor = theme.hoverBg;
            e.currentTarget.style.color = theme.text;
          }}
          onMouseLeave={(e) => {
            e.currentTarget.style.backgroundColor = "transparent";
            e.currentTarget.style.color = theme.muted;
          }}
        >
          <Plus size={12} />
        </button>
      )}
    </div>
  );
}
