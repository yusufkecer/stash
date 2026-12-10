import { useEffect, useRef } from "react";
import { Bell } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";
import type { DockSide } from "@/lib/types";

/** Pointer travel (px) before a press on the tab counts as a drag instead of a click. */
const DRAG_THRESHOLD = 4;

interface SideNoteTabProps {
  theme: NoteTheme;
  locale?: AppLocale;
  title: string;
  side: DockSide;
  hasReminder?: boolean;
  /** Click: the note opens out of the tab. */
  onOpen: () => void;
  /** Right-click: the tab's menu (open, detach). */
  onMenu?: () => void;
  /** The tab is pressed (it may become a click or a drag). */
  onPress?: () => void;
  /** A press ended without becoming a drag (released, cancelled or abandoned). */
  onRelease?: () => void;
  /** Dragging the tab slides it along its edge; the rail clamps and saves the place. */
  onDragStart?: () => void;
  onDragMove?: (delta: number) => void;
  onDragEnd?: () => void;
}

/**
 * A tucked note on a screen edge: a slim strip in the note's color with its title, upright on
 * the left/right edge and lying flat on the top edge. Click opens the note, drag moves the
 * tab along the edge, right-click opens its menu.
 */
export function SideNoteTab({
  theme,
  locale = "tr",
  title,
  side,
  hasReminder = false,
  onOpen,
  onMenu,
  onPress,
  onRelease,
  onDragStart,
  onDragMove,
  onDragEnd,
}: SideNoteTabProps) {
  const t = getMessages(locale);
  const isTop = side === "top";

  const pressRef = useRef<{ pointerId: number; start: number; dragging: boolean } | null>(null);
  const onDragEndRef = useRef(onDragEnd);
  onDragEndRef.current = onDragEnd;
  const onReleaseRef = useRef(onRelease);
  onReleaseRef.current = onRelease;
  /** A press is over: a drag ends, a plain press is released. */
  const endPress = (dragging: boolean) => {
    if (dragging) onDragEndRef.current?.();
    else onReleaseRef.current?.();
  };

  const along = (e: React.PointerEvent) => (isTop ? e.screenX : e.screenY);

  const release = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
      e.currentTarget.releasePointerCapture?.(e.pointerId);
    }
  };

  // A drag must always end: also when the window loses focus mid-drag or the tab is removed
  // (otherwise the rail would keep taking the mouse along the whole edge)
  useEffect(() => {
    const abandon = () => {
      const press = pressRef.current;
      pressRef.current = null;
      if (press) endPress(press.dragging);
    };
    window.addEventListener("blur", abandon);
    return () => {
      window.removeEventListener("blur", abandon);
      abandon();
    };
  }, []);

  const label = title.trim() || t.untitledShort;
  const edgeRadius = isTop
    ? "rounded-b-[10px]"
    : side === "left"
      ? "rounded-r-[10px]"
      : "rounded-l-[10px]";

  return (
    <button
      type="button"
      title={`${label}\n${t.sideTabHint}`}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        pressRef.current = { pointerId: e.pointerId, start: along(e), dragging: false };
        onPress?.();
      }}
      onPointerMove={(e) => {
        const press = pressRef.current;
        if (!press || press.pointerId !== e.pointerId) return;
        const delta = along(e) - press.start;
        if (!press.dragging) {
          if (Math.abs(delta) < DRAG_THRESHOLD) return;
          press.dragging = true;
          onDragStart?.();
        }
        onDragMove?.(delta);
      }}
      onPointerUp={(e) => {
        const press = pressRef.current;
        if (!press || press.pointerId !== e.pointerId) return;
        pressRef.current = null;
        release(e);
        if (press.dragging) onDragEnd?.();
        else {
          onOpen();
          onRelease?.();
        }
      }}
      onPointerCancel={(e) => {
        const press = pressRef.current;
        if (!press || press.pointerId !== e.pointerId) return;
        pressRef.current = null;
        endPress(press.dragging);
      }}
      onLostPointerCapture={(e) => {
        const press = pressRef.current;
        if (!press || press.pointerId !== e.pointerId) return;
        pressRef.current = null;
        endPress(press.dragging);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onOpen();
        }
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu?.();
      }}
      className={`group flex h-full w-full cursor-pointer select-none items-center gap-1.5 overflow-hidden transition-[filter] duration-150 hover:brightness-[1.06] ${edgeRadius} ${
        isTop ? "flex-row justify-center px-2.5" : "flex-col justify-start py-2.5"
      }`}
      style={{
        backgroundColor: `rgb(${theme.surfaceRgb})`,
        color: theme.text,
        // The screen edge side stays open: the tab looks like part of the edge
        borderStyle: "solid",
        borderColor: theme.border,
        borderWidth: isTop ? "0 1px 1px 1px" : side === "left" ? "1px 1px 1px 0" : "1px 0 1px 1px",
        boxShadow: isTop
          ? `inset 0 2px 0 ${theme.accent}`
          : side === "left"
            ? `inset 2px 0 0 ${theme.accent}`
            : `inset -2px 0 0 ${theme.accent}`,
      }}
    >
      {hasReminder && (
        <Bell
          size={11}
          aria-label={t.dockHasReminder}
          className="shrink-0"
          style={{ color: theme.accent }}
        />
      )}
      <span
        className={`truncate text-[11.5px] font-semibold tracking-wide ${
          isTop ? "max-w-full" : "writing-vertical max-h-full"
        }`}
      >
        {label}
      </span>
    </button>
  );
}
