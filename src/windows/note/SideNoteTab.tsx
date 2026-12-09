import { useEffect, useRef } from "react";
import { GripHorizontal, Unplug } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";
import type { DockSide } from "@/lib/types";

interface SideNoteTabProps {
  theme: NoteTheme;
  locale?: AppLocale;
  title: string;
  opacity: number;
  side: DockSide;
  onOpen: () => void;
  onUndock: () => void;
  /** Vertical drag of the grip: the rail moves the tab, then saves it on release. */
  onDragStart?: () => void;
  onDragMove?: (deltaY: number) => void;
  onDragEnd?: () => void;
}

export function SideNoteTab({
  theme,
  locale = "tr",
  title,
  opacity,
  side,
  onOpen,
  onUndock,
  onDragStart,
  onDragMove,
  onDragEnd,
}: SideNoteTabProps) {
  const t = getMessages(locale);
  const isLeft = side === "left";

  // Tabs only slide vertically along their edge; the rail clamps and saves the position
  const dragRef = useRef<{ pointerId: number; startScreenY: number } | null>(null);
  const onDragEndRef = useRef(onDragEnd);
  onDragEndRef.current = onDragEnd;

  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    dragRef.current = null;
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
      e.currentTarget.releasePointerCapture?.(e.pointerId);
    }
    onDragEnd?.();
  };

  // A drag must always end: also when the window loses focus mid-drag or the tab is removed
  // (otherwise the rail would keep taking the mouse along the whole edge)
  useEffect(() => {
    const abandon = () => {
      if (!dragRef.current) return;
      dragRef.current = null;
      onDragEndRef.current?.();
    };
    window.addEventListener("blur", abandon);
    return () => {
      window.removeEventListener("blur", abandon);
      abandon();
    };
  }, []);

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
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.preventDefault();
          e.currentTarget.setPointerCapture?.(e.pointerId);
          dragRef.current = { pointerId: e.pointerId, startScreenY: e.screenY };
          onDragStart?.();
        }}
        onPointerMove={(e) => {
          const drag = dragRef.current;
          if (!drag || drag.pointerId !== e.pointerId) return;
          onDragMove?.(e.screenY - drag.startScreenY);
        }}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onLostPointerCapture={endDrag}
        title={t.sideNoteDragTitle}
        className="flex h-8 w-full cursor-grab items-center justify-center rounded-md opacity-55 transition-all hover:opacity-100 active:cursor-grabbing"
        style={{ color: theme.muted }}
      >
        <GripHorizontal size={15} className="pointer-events-none" />
      </div>

      {/* Vertical note title button — click to open the note out beside the edge */}
      <button
        type="button"
        onClick={onOpen}
        title={t.dockOpenNote}
        className="flex flex-1 w-full cursor-pointer flex-col items-center justify-center gap-2 overflow-hidden px-1 py-1"
      >
        <span className="writing-vertical max-h-[115px] truncate text-[12px] font-semibold tracking-wide">
          {title.trim() || t.untitledShort}
        </span>
      </button>

      {/* Detach: turns the tab back into an ordinary floating note */}
      <button
        type="button"
        onClick={onUndock}
        title={t.dockDetach}
        className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md opacity-60 transition-all group-hover:opacity-100"
        style={{ color: theme.accent }}
      >
        <Unplug size={13} />
      </button>
    </div>
  );
}
