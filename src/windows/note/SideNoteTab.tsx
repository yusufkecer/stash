import { ChevronLeft, ChevronRight, GripHorizontal } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";
import type { DockSide } from "@/lib/types";

interface SideNoteTabProps {
  theme: NoteTheme;
  locale?: AppLocale;
  title: string;
  opacity: number;
  side: DockSide;
  onUndock: () => void;
}

export function SideNoteTab({
  theme,
  locale = "tr",
  title,
  opacity,
  side,
  onUndock,
}: SideNoteTabProps) {
  const t = getMessages(locale);
  const isLeft = side === "left";

  return (
    <div
      className={`group flex h-full w-full flex-col items-center justify-between py-2 select-none transition-colors duration-150 ${
        isLeft ? "rounded-r-xl" : "rounded-l-xl"
      }`}
      style={{
        backgroundColor: `rgba(${theme.surfaceRgb}, ${Math.max(0.84, opacity)})`,
        color: theme.text,
        borderTop: `1px solid ${theme.border}`,
        borderBottom: `1px solid ${theme.border}`,
        borderLeft: isLeft
          ? `3px solid ${theme.accent}`
          : `1px solid ${theme.border}`,
        borderRight: isLeft
          ? `1px solid ${theme.border}`
          : `3px solid ${theme.accent}`,
      }}
    >
      {/* Drag grip to reposition vertically along screen edge */}
      <div
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          e.preventDefault();
          void stashApi.startWindowDragging();
        }}
        title={t.sideNoteExpandTitle}
        className="flex h-8 w-full cursor-grab items-center justify-center rounded-md opacity-55 transition-all hover:opacity-100 active:cursor-grabbing"
        style={{ color: theme.muted }}
      >
        <GripHorizontal size={15} className="pointer-events-none" />
      </div>

      {/* Vertical note title button — click to expand back */}
      <button
        type="button"
        onClick={onUndock}
        title={locale === "en" ? "Expand note" : "Notu genişlet"}
        className="flex flex-1 w-full cursor-pointer flex-col items-center justify-center gap-2 overflow-hidden px-1 py-1"
      >
        <span className="writing-vertical max-h-[115px] truncate text-[12px] font-semibold tracking-wide">
          {title.trim() || t.untitledShort}
        </span>
      </button>

      {/* Expand icon hint */}
      <button
        type="button"
        onClick={onUndock}
        title={locale === "en" ? "Expand note" : "Notu genişlet"}
        className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md opacity-60 transition-all group-hover:opacity-100"
        style={{ color: theme.accent }}
      >
        {isLeft ? <ChevronRight size={14} /> : <ChevronLeft size={14} />}
      </button>
    </div>
  );
}
