import { useEffect, useRef } from "react";
import {
  Archive,
  Check,
  FilePlus2,
  Minus,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  RotateCcw,
  Trash2,
} from "lucide-react";

import { getMessages, getThemeLabel, type AppLocale } from "@/lib/i18n";
import { THEME_LIST, type NoteTheme } from "@/lib/themes";
import type { DockSide, ThemeId } from "@/lib/types";

interface AppearancePopoverProps {
  theme: NoteTheme;
  locale?: AppLocale;
  opacity: number;
  fontScale: number;
  dockSide: DockSide | null;
  tabCount: number;
  isLocked: boolean;
  onSelectColor: (color: ThemeId) => void;
  onChangeOpacity: (opacity: number) => void;
  onChangeFontScale: (scale: number) => void;
  onDock: (side: DockSide) => void;
  onAddTab: () => void;
  onArchive: () => void;
  onTrash: () => void;
  onClose: () => void;
}

export function AppearancePopover({
  theme,
  locale = "tr",
  opacity,
  fontScale,
  dockSide,
  tabCount,
  isLocked,
  onSelectColor,
  onChangeOpacity,
  onChangeFontScale,
  onDock,
  onAddTab,
  onArchive,
  onTrash,
  onClose,
}: AppearancePopoverProps) {
  const t = getMessages(locale);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handlePointerDown = (e: MouseEvent) => {
      // The button that toggles this popover closes it itself (closing here first
      // would make that click open it right again)
      if ((e.target as HTMLElement | null)?.closest?.("[data-popover-toggle]")) return;
      if (ref.current && !ref.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("mousedown", handlePointerDown);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("mousedown", handlePointerDown);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [onClose]);

  const opacityPct = Math.round(opacity * 100);
  const zoomPct = Math.round(fontScale * 100);

  return (
    <div
      ref={ref}
      className={`stash-scroll absolute right-2.5 z-50 w-56 overflow-y-auto rounded-xl p-3 shadow-xl select-none ${
        // At an edge the note has no title bar: the popover sits right under the chips
        dockSide ? "top-2 max-h-[calc(100%-1rem)]" : "top-10 max-h-[calc(100%-3rem)]"
      }`}
      style={{
        backgroundColor: theme.popoverBg,
        border: `1px solid ${theme.border}`,
        color: theme.text,
        boxShadow: theme.isDark
          ? "0 14px 32px rgba(0, 0, 0, 0.48), 0 1px 0 rgba(255,255,255,0.06) inset"
          : "0 12px 28px rgba(15, 23, 42, 0.14), 0 1px 0 rgba(255,255,255,0.8) inset",
      }}
    >
      {/* Color Swatches */}
      <div className="mb-3">
        <div
          className="mb-2 text-[11px] font-medium uppercase tracking-wide"
          style={{ color: theme.muted }}
        >
          {t.colorTheme}
        </div>
        <div className="grid grid-cols-4 gap-2">
          {THEME_LIST.map((item) => {
            const active = item.id === theme.id;
            return (
              <button
                key={item.id}
                type="button"
                title={getThemeLabel(item.id, locale)}
                onClick={() => onSelectColor(item.id)}
                className="flex h-7 w-full cursor-pointer items-center justify-center rounded-lg transition-transform duration-100 hover:scale-105"
                style={{
                  backgroundColor: item.swatch,
                  border: active
                    ? `2px solid ${theme.accent}`
                    : `1px solid ${
                        item.isDark
                          ? "rgba(255,255,255,0.16)"
                          : "rgba(0,0,0,0.08)"
                      }`,
                }}
              >
                {active && (
                  <Check
                    size={12}
                    strokeWidth={2.6}
                    color={item.isDark ? "#FFFFFF" : "#1C1917"}
                  />
                )}
              </button>
            );
          })}
        </div>
      </div>

      {/* Opacity Slider */}
      <div
        className="mb-2.5 border-t pt-2.5"
        style={{ borderColor: theme.border }}
      >
        <div className="mb-1 flex items-center justify-between text-[11px]">
          <span className="font-medium" style={{ color: theme.muted }}>
            {t.opacity}
          </span>
          <span className="tabular-nums font-medium">{opacityPct}%</span>
        </div>
        <input
          type="range"
          min={45}
          max={100}
          step={1}
          value={opacityPct}
          onChange={(e) => onChangeOpacity(Number(e.target.value) / 100)}
          className="stash-range w-full cursor-pointer"
          style={{
            color: theme.accent,
            background: theme.isDark
              ? "rgba(255,255,255,0.12)"
              : "rgba(0,0,0,0.1)",
          }}
        />
      </div>

      {/* Font Zoom */}
      <div
        className="mb-2.5 border-t pt-2.5"
        style={{ borderColor: theme.border }}
      >
        <div className="mb-1.5 flex items-center justify-between text-[11px]">
          <span className="font-medium" style={{ color: theme.muted }}>
            {t.fontSize}
          </span>
          <span className="tabular-nums font-medium">{zoomPct}%</span>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() =>
              onChangeFontScale(Math.max(0.75, +(fontScale - 0.1).toFixed(2)))
            }
            className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{ backgroundColor: theme.hoverBg }}
            title={t.decreaseFont}
          >
            <Minus size={12} />
          </button>
          <button
            type="button"
            onClick={() => onChangeFontScale(1)}
            className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{ backgroundColor: theme.hoverBg }}
            title={t.resetFont}
          >
            <RotateCcw size={11} />
          </button>
          <button
            type="button"
            onClick={() =>
              onChangeFontScale(Math.min(1.75, +(fontScale + 0.1).toFixed(2)))
            }
            className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{ backgroundColor: theme.hoverBg }}
            title={t.increaseFont}
          >
            <Plus size={12} />
          </button>
        </div>
      </div>

      {/* Edge Docking (Side Note) */}
      <div
        className="mb-2.5 border-t pt-2.5"
        style={{ borderColor: theme.border }}
      >
        <div
          className="mb-1.5 text-[11px] font-medium"
          style={{ color: theme.muted }}
        >
          {t.edgeDockTitle}
        </div>
        <div className="grid grid-cols-3 gap-1.5">
          <button
            type="button"
            onClick={() => {
              onDock("left");
              onClose();
            }}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor:
                dockSide === "left" ? theme.activeBg : theme.hoverBg,
              color: dockSide === "left" ? theme.accent : theme.text,
            }}
          >
            <PanelLeft size={12} />
            {locale === "en" ? "Left" : "Sol"}
          </button>
          <button
            type="button"
            onClick={() => {
              onDock("right");
              onClose();
            }}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor:
                dockSide === "right" ? theme.activeBg : theme.hoverBg,
              color: dockSide === "right" ? theme.accent : theme.text,
            }}
          >
            {locale === "en" ? "Right" : "Sağ"}
            <PanelRight size={12} />
          </button>
          <button
            type="button"
            onClick={() => {
              onDock("top");
              onClose();
            }}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor:
                dockSide === "top" ? theme.activeBg : theme.hoverBg,
              color: dockSide === "top" ? theme.accent : theme.text,
            }}
          >
            <PanelTop size={12} />
            {locale === "en" ? "Top" : "Üst"}
          </button>
        </div>
      </div>

      {/* Note Actions: Add Tab, Archive, Trash */}
      <div
        className="flex flex-col gap-1 border-t pt-2"
        style={{ borderColor: theme.border }}
      >
        {!isLocked && tabCount < 3 && (
          <button
            type="button"
            onClick={() => {
              onAddTab();
              onClose();
            }}
            className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-xs font-medium transition-colors"
            style={{ color: theme.text }}
            onMouseEnter={(e) => {
              e.currentTarget.style.backgroundColor = theme.hoverBg;
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = "transparent";
            }}
          >
            <FilePlus2 size={13} style={{ color: theme.accent }} />
            {t.addPageTab} ({tabCount}/3)
          </button>
        )}

        <div className="grid grid-cols-2 gap-1.5 pt-0.5">
          <button
            type="button"
            onClick={() => {
              onArchive();
              onClose();
            }}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium transition-colors"
            style={{ backgroundColor: theme.hoverBg, color: theme.muted }}
          >
            <Archive size={12} />
            {t.archive}
          </button>
          <button
            type="button"
            onClick={() => {
              onTrash();
              onClose();
            }}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-lg py-1.5 text-xs font-medium text-red-500 transition-colors hover:bg-red-500/15"
            style={{ backgroundColor: "rgba(239, 68, 68, 0.08)" }}
          >
            <Trash2 size={12} />
            {t.trash}
          </button>
        </div>
      </div>
    </div>
  );
}
