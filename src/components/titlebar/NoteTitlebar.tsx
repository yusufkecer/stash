import {
  Bell,
  ChevronDown,
  ChevronUp,
  LayoutGrid,
  Lock,
  Palette,
  Pin,
  Plus,
  Unlock,
  X,
} from "lucide-react";

import { stashApi } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";

interface NoteTitlebarProps {
  theme: NoteTheme;
  title: string;
  isHovered: boolean;
  isPinned: boolean;
  isLocked: boolean;
  isCollapsed: boolean;
  hasReminder: boolean;
  isReminderOpen: boolean;
  isAppearanceOpen: boolean;
  onNewNote: () => void;
  onOpenHub: () => void;
  onTogglePin: () => void;
  onToggleLock: () => void;
  onToggleCollapse: () => void;
  onToggleReminder: () => void;
  onToggleAppearance: () => void;
  onClose: () => void;
}

export function NoteTitlebar({
  theme,
  title,
  isHovered,
  isPinned,
  isLocked,
  isCollapsed,
  hasReminder,
  isReminderOpen,
  isAppearanceOpen,
  onNewNote,
  onOpenHub,
  onTogglePin,
  onToggleLock,
  onToggleCollapse,
  onToggleReminder,
  onToggleAppearance,
  onClose,
}: NoteTitlebarProps) {
  const showControls =
    isHovered || isCollapsed || isAppearanceOpen || isReminderOpen;

  const btnStyle = (active = false) => ({
    color: active ? theme.accent : theme.muted,
    backgroundColor: active ? theme.activeBg : "transparent",
  });

  return (
    <header
      onMouseDown={(e) => {
        if (e.button !== 0 || e.detail !== 1) return;
        if ((e.target as HTMLElement).closest("button")) return;
        void stashApi.startWindowDragging();
      }}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        e.preventDefault();
        onToggleCollapse();
      }}
      className="relative flex h-10 shrink-0 items-center justify-between px-2.5 select-none transition-colors duration-150"
      style={{
        backgroundColor: showControls
          ? `rgba(${theme.headerRgb}, 0.55)`
          : "transparent",
        borderBottom:
          showControls && !isCollapsed
            ? `1px solid ${theme.border}`
            : "1px solid transparent",
      }}
    >
      {/* Left section: accent dot + quick actions */}
      <div className="flex min-w-0 flex-1 items-center gap-1">
        <span
          className="mx-1 h-2 w-2 shrink-0 rounded-full"
          style={{ backgroundColor: theme.accent }}
        />

        {/* Quiet status hints when unhovered & expanded */}
        {!showControls && (isPinned || isLocked || hasReminder) && (
          <div className="flex items-center gap-1 opacity-60">
            {isPinned && <Pin size={11} style={{ color: theme.accent }} />}
            {isLocked && <Lock size={11} style={{ color: theme.muted }} />}
            {hasReminder && <Bell size={11} style={{ color: theme.accent }} />}
          </div>
        )}

        {/* Collapsed note title preview */}
        {isCollapsed && (
          <span
            className="truncate pl-1 text-xs font-medium"
            style={{ color: theme.text }}
          >
            {title.trim() || "Başlıksız Not"}
          </span>
        )}

        {/* Hover left controls */}
        {!isCollapsed && (
          <div
            className="flex items-center gap-0.5 transition-opacity duration-150"
            style={{
              opacity: showControls ? 1 : 0,
              pointerEvents: showControls ? "auto" : "none",
            }}
          >
            <button
              type="button"
              onClick={onNewNote}
              title="Yeni Not (Ctrl+Shift+N)"
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={btnStyle(false)}
              onMouseEnter={(e) => {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }}
            >
              <Plus size={14} strokeWidth={2.2} />
            </button>
            <button
              type="button"
              onClick={onOpenHub}
              title="Not Yöneticisi (Hub)"
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={btnStyle(false)}
              onMouseEnter={(e) => {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }}
            >
              <LayoutGrid size={13} />
            </button>
          </div>
        )}
      </div>

      {/* Right section: pin, lock, reminder, collapse, appearance, close */}
      <div
        className="flex shrink-0 items-center gap-0.5 transition-opacity duration-150"
        style={{
          opacity: showControls ? 1 : 0,
          pointerEvents: showControls ? "auto" : "none",
        }}
      >
        <button
          type="button"
          onClick={onTogglePin}
          title={isPinned ? "Üstte Sabitlemeyi Kaldır" : "Her Zaman Üstte Tut"}
          className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
          style={btnStyle(isPinned)}
          onMouseEnter={(e) => {
            if (!isPinned) {
              e.currentTarget.style.backgroundColor = theme.hoverBg;
              e.currentTarget.style.color = theme.text;
            }
          }}
          onMouseLeave={(e) => {
            if (!isPinned) {
              e.currentTarget.style.backgroundColor = "transparent";
              e.currentTarget.style.color = theme.muted;
            }
          }}
        >
          <Pin
            size={13}
            className={
              isPinned
                ? "rotate-45 transition-transform"
                : "transition-transform"
            }
          />
        </button>

        {!isCollapsed && (
          <button
            type="button"
            onClick={onToggleLock}
            title={
              isLocked
                ? "Kilidi Aç (Ctrl+L)"
                : "Düzenlemeyi Kilitle (Ctrl+L)"
            }
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={btnStyle(isLocked)}
            onMouseEnter={(e) => {
              if (!isLocked) {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }
            }}
            onMouseLeave={(e) => {
              if (!isLocked) {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }
            }}
          >
            {isLocked ? <Lock size={13} /> : <Unlock size={13} />}
          </button>
        )}

        {!isCollapsed && (
          <button
            type="button"
            onClick={onToggleReminder}
            title="Hatırlatıcı Ayarla"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={btnStyle(hasReminder || isReminderOpen)}
            onMouseEnter={(e) => {
              if (!hasReminder && !isReminderOpen) {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }
            }}
            onMouseLeave={(e) => {
              if (!hasReminder && !isReminderOpen) {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }
            }}
          >
            <Bell size={13} />
          </button>
        )}

        <button
          type="button"
          onClick={onToggleCollapse}
          title={isCollapsed ? "Genişlet (Ctrl+M)" : "Daralt (Ctrl+M)"}
          className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
          style={btnStyle(isCollapsed)}
          onMouseEnter={(e) => {
            if (!isCollapsed) {
              e.currentTarget.style.backgroundColor = theme.hoverBg;
              e.currentTarget.style.color = theme.text;
            }
          }}
          onMouseLeave={(e) => {
            if (!isCollapsed) {
              e.currentTarget.style.backgroundColor = "transparent";
              e.currentTarget.style.color = theme.muted;
            }
          }}
        >
          {isCollapsed ? <ChevronDown size={14} /> : <ChevronUp size={14} />}
        </button>

        {!isCollapsed && (
          <button
            type="button"
            onClick={onToggleAppearance}
            title="Görünüm, Sekme, Kenara Sabitle & Arşiv"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={btnStyle(isAppearanceOpen)}
            onMouseEnter={(e) => {
              if (!isAppearanceOpen) {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }
            }}
            onMouseLeave={(e) => {
              if (!isAppearanceOpen) {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }
            }}
          >
            <Palette size={13} />
          </button>
        )}

        <button
          type="button"
          onClick={onClose}
          title="Notu Gizle (Hub'dan geri açılabilir)"
          className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
          style={btnStyle(false)}
          onMouseEnter={(e) => {
            e.currentTarget.style.backgroundColor = "rgba(220, 38, 38, 0.14)";
            e.currentTarget.style.color = "#DC2626";
          }}
          onMouseLeave={(e) => {
            e.currentTarget.style.backgroundColor = "transparent";
            e.currentTarget.style.color = theme.muted;
          }}
        >
          <X size={14} />
        </button>
      </div>
    </header>
  );
}
