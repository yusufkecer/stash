import type { ReactNode } from "react";
import {
  Bell,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Lock,
  Palette,
  Plus,
  Unlock,
  Unplug,
  X,
} from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";
import type { DockSide } from "@/lib/types";

interface DockedNoteHeaderProps {
  theme: NoteTheme;
  locale?: AppLocale;
  title: string;
  side: DockSide;
  /** On the top edge the chips sit on the spine itself instead of floating above the note. */
  onSpine?: boolean;
  isLocked: boolean;
  isKeepOpen: boolean;
  hasReminder: boolean;
  isReminderOpen: boolean;
  isAppearanceOpen: boolean;
  onTuck: () => void;
  onUndock: () => void;
  onNewNote: () => void;
  onToggleLock: () => void;
  onToggleReminder: () => void;
  onToggleAppearance: () => void;
  onClose: () => void;
}

/**
 * Header of a note opened out of its edge tab: separate chips (tuck arrow, title, actions)
 * instead of the free note's title bar. A docked note cannot be collapsed: it is either
 * opened out like this or tucked into its tab.
 */
export function DockedNoteHeader({
  theme,
  locale = "tr",
  title,
  side,
  onSpine = false,
  isLocked,
  isKeepOpen,
  hasReminder,
  isReminderOpen,
  isAppearanceOpen,
  onTuck,
  onUndock,
  onNewNote,
  onToggleLock,
  onToggleReminder,
  onToggleAppearance,
  onClose,
}: DockedNoteHeaderProps) {
  const t = getMessages(locale);

  const chipStyle = {
    backgroundColor: onSpine ? `rgba(${theme.headerRgb}, 0.75)` : `rgb(${theme.surfaceRgb})`,
    color: theme.text,
    border: `1px solid ${theme.border}`,
    boxShadow: onSpine ? "none" : "0 1px 3px rgba(0, 0, 0, 0.18)",
  };
  const chip = `flex shrink-0 items-center rounded-lg ${onSpine ? "h-6" : "h-7"}`;

  const iconButton = (
    label: string,
    onClick: () => void,
    icon: ReactNode,
    active = false,
    danger = false
  ) => (
    <button
      type="button"
      onClick={onClick}
      title={label}
      aria-label={label}
      aria-pressed={active || undefined}
      className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
      style={{
        color: active ? theme.accent : theme.muted,
        backgroundColor: active ? theme.activeBg : "transparent",
      }}
      onMouseEnter={(e) => {
        if (active) return;
        e.currentTarget.style.backgroundColor = danger ? "rgba(220, 38, 38, 0.14)" : theme.hoverBg;
        e.currentTarget.style.color = danger ? "#DC2626" : theme.text;
      }}
      onMouseLeave={(e) => {
        if (active) return;
        e.currentTarget.style.backgroundColor = "transparent";
        e.currentTarget.style.color = theme.muted;
      }}
    >
      {icon}
    </button>
  );

  const TuckIcon = side === "right" ? ChevronRight : side === "top" ? ChevronUp : ChevronLeft;

  return (
    <div
      data-testid="docked-header"
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        onTuck();
      }}
      className={`flex min-w-0 select-none items-center gap-1.5 ${
        onSpine ? "h-full w-full px-1.5" : "h-[36px] shrink-0 px-0.5 pb-1.5"
      }`}
    >
      <button
        type="button"
        onClick={onTuck}
        title={t.dockTuck}
        aria-label={t.dockTuck}
        className={`${chip} w-7 cursor-pointer justify-center transition-[filter] hover:brightness-95`}
        style={{ ...chipStyle, color: theme.accent }}
      >
        <TuckIcon size={15} strokeWidth={2.4} />
      </button>

      <div
        className={`${chip} min-w-0 shrink px-3 text-[12px] font-semibold`}
        style={chipStyle}
        title={title.trim() || t.untitledNote}
      >
        <span className="truncate">{title.trim() || t.untitledNote}</span>
      </div>

      <div className="min-w-0 flex-1" />

      <div className={`${chip} gap-0.5 px-0.5`} style={chipStyle}>
        {iconButton(t.newNoteShortcut, onNewNote, <Plus size={14} strokeWidth={2.2} />)}
        {iconButton(
          hasReminder ? t.reminderActive : t.setReminder,
          onToggleReminder,
          <Bell size={13} />,
          hasReminder || isReminderOpen
        )}
        {iconButton(
          isLocked ? t.unlockNote : t.lockNote,
          onToggleLock,
          isLocked ? <Lock size={13} /> : <Unlock size={13} />,
          isLocked
        )}
        {iconButton(t.appearanceMenu, onToggleAppearance, <Palette size={13} />, isAppearanceOpen)}
        {iconButton(t.dockDetach, onUndock, <Unplug size={13} />)}
        {!isKeepOpen && iconButton(t.closeNote, onClose, <X size={14} />, false, true)}
      </div>
    </div>
  );
}
