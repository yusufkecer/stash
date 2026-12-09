import {
  Bell,
  ChevronDown,
  ChevronUp,
  EyeOff,
  LayoutGrid,
  Lock,
  Palette,
  Pin,
  Plus,
  Unlock,
  X,
} from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";
import type { PointerEvent as ReactPointerEvent } from "react";

export interface TitlebarDragHandlers {
  onPointerDown: (e: ReactPointerEvent<HTMLElement>) => void;
  onPointerUp: (e: ReactPointerEvent<HTMLElement>) => void;
  onPointerCancel: (e: ReactPointerEvent<HTMLElement>) => void;
  onLostPointerCapture: (e: ReactPointerEvent<HTMLElement>) => void;
}

interface NoteTitlebarProps {
  theme: NoteTheme;
  locale?: AppLocale;
  title: string;
  isHovered: boolean;
  isPinned: boolean;
  isLocked: boolean;
  isObscured?: boolean;
  isKeepOpen: boolean;
  isCollapsed: boolean;
  hasReminder: boolean;
  isReminderOpen: boolean;
  isAppearanceOpen: boolean;
  onNewNote: () => void;
  onOpenHub: () => void;
  onTogglePin: () => void;
  onToggleLock: () => void;
  onToggleObscured?: () => void;
  onToggleKeepOpen: () => void;
  onToggleCollapse: () => void;
  onToggleReminder: () => void;
  onToggleAppearance: () => void;
  onClose: () => void;
  /** Custom header drag (drag-to-edge docking); falls back to the native window drag. */
  dragHandlers?: TitlebarDragHandlers;
  /** Only drawn (the pill shown while a note folds): its buttons have no tooltips. */
  decorative?: boolean;
}

export function NoteTitlebar({
  theme,
  locale = "tr",
  title,
  isHovered,
  isPinned,
  isLocked,
  isObscured = false,
  isKeepOpen,
  isCollapsed,
  hasReminder,
  isReminderOpen,
  isAppearanceOpen,
  onNewNote,
  onOpenHub,
  onTogglePin,
  onToggleLock,
  onToggleObscured,
  onToggleKeepOpen,
  onToggleCollapse,
  onToggleReminder,
  onToggleAppearance,
  onClose,
  dragHandlers,
  decorative = false,
}: NoteTitlebarProps) {
  const t = getMessages(locale);
  const tip = (text: string) => (decorative ? undefined : text);
  const showControls =
    isHovered || isCollapsed || isAppearanceOpen || isReminderOpen;

  const btnStyle = (active = false) => ({
    color: active ? theme.accent : theme.muted,
    backgroundColor: active ? theme.activeBg : "transparent",
  });

  return (
    <header
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        if ((e.target as HTMLElement).closest("button")) return;
        if (dragHandlers) {
          dragHandlers.onPointerDown(e);
        } else {
          void stashApi.startWindowDragging();
        }
      }}
      onPointerUp={dragHandlers?.onPointerUp}
      onPointerCancel={dragHandlers?.onPointerCancel}
      onLostPointerCapture={dragHandlers?.onLostPointerCapture}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        e.preventDefault();
        onToggleCollapse();
      }}
      className={`relative flex shrink-0 items-center justify-between select-none transition-colors duration-150 ${
        isCollapsed ? "min-h-[38px] flex-1 px-2" : "h-10 px-2.5"
      }`}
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
        {/* Accent dot doubles as the "keep open" toggle: a ring marks a note that cannot be closed */}
        <button
          type="button"
          onClick={onToggleKeepOpen}
          title={tip(isKeepOpen ? t.keepOpenOn : t.keepOpenOff)}
          aria-pressed={isKeepOpen}
          className="flex h-6 w-4 shrink-0 cursor-pointer items-center justify-center"
        >
          <span
            className="block h-2 w-2 rounded-full transition-shadow duration-150"
            style={{
              backgroundColor: theme.accent,
              boxShadow: isKeepOpen
                ? `0 0 0 1.5px rgb(${theme.headerRgb}), 0 0 0 3px ${theme.accent}`
                : "none",
            }}
          />
        </button>

        {/* Quiet status hints when unhovered & expanded */}
        {!showControls && (isPinned || isLocked || isObscured || hasReminder) && (
          <div data-testid="titlebar-hints" className="flex items-center gap-1 opacity-60">
            {isPinned && <Pin size={11} style={{ color: theme.accent }} />}
            {isLocked && <Lock size={11} style={{ color: theme.muted }} />}
            {isObscured && <EyeOff size={11} style={{ color: theme.muted }} />}
            {hasReminder && <Bell size={11} style={{ color: theme.accent }} />}
          </div>
        )}

        {/* Collapsed note title preview */}
        {isCollapsed && (
          <span
            className="truncate pl-1 text-xs font-medium"
            style={{ color: theme.text }}
          >
            {title.trim() || t.untitledNote}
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
              title={tip(t.newNoteShortcut)}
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
              title={tip(t.openHub)}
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
        {!isCollapsed && (
        <button
          type="button"
          onClick={onTogglePin}
          title={tip(isPinned ? t.unpin : t.pinOnTop)}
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
        )}

        {!isCollapsed && onToggleObscured && (
          <button
            type="button"
            onClick={onToggleObscured}
            title={tip(isObscured ? t.unobscureNote : t.obscureNote)}
            aria-pressed={isObscured}
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={btnStyle(isObscured)}
            onMouseEnter={(e) => {
              if (!isObscured) {
                e.currentTarget.style.backgroundColor = theme.hoverBg;
                e.currentTarget.style.color = theme.text;
              }
            }}
            onMouseLeave={(e) => {
              if (!isObscured) {
                e.currentTarget.style.backgroundColor = "transparent";
                e.currentTarget.style.color = theme.muted;
              }
            }}
          >
            <EyeOff size={13} />
          </button>
        )}

        {!isCollapsed && (
          <button
            type="button"
            onClick={onToggleLock}
            title={tip(isLocked ? t.unlockNote : t.lockNote)}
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
            data-popover-toggle
            title={tip(hasReminder ? t.reminderActive : t.setReminder)}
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
          title={tip(isCollapsed ? t.expandNote : t.collapseNote)}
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
            data-popover-toggle
            title={tip(t.appearanceMenu)}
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

        {!isKeepOpen && (
        <button
          type="button"
          onClick={onClose}
          title={tip(t.closeNote)}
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
        )}
      </div>
    </header>
  );
}
