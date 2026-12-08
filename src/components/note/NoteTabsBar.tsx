import { useState } from "react";
import { Plus, X } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";
import type { NoteTab } from "@/lib/types";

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
            className="group relative flex h-5 max-w-[110px] cursor-pointer items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-colors"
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
                className="flex h-3.5 w-3.5 cursor-pointer items-center justify-center rounded opacity-0 transition-opacity hover:bg-black/10 group-hover:opacity-75"
              >
                <X size={10} />
              </button>
            )}
          </div>
        );
      })}

      {!isLocked && tabs.length < 3 && (
        <button
          type="button"
          onClick={onAddTab}
          title={t.addPageTooltip}
          className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md transition-colors"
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
