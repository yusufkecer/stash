import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Bell,
  Check,
  CheckSquare,
  ChevronDown,
  ClipboardPaste,
  DatabaseBackup,
  Download,
  Eye,
  EyeOff,
  FolderArchive,
  Hash,
  Layers,
  Lock,
  Minus,
  Palette,
  PanelLeft,
  PanelRight,
  PanelTop,
  Pin,
  Plus,
  Power,
  RotateCcw,
  Search,
  StickyNote,
  Trash2,
  Upload,
  X,
} from "lucide-react";

import stashLogo from "../../../src-tauri/icons/128x128.png";
import { CommandPalette } from "@/components/command/CommandPalette";
import { NoteCardPreview } from "@/components/hub/NoteCardPreview";
import { SyncPanel } from "@/components/hub/SyncPanel";
import { useNoteSearch } from "@/lib/useNoteSearch";
import {
  foldForMatch,
  getThemeLabel,
  useAppLocale,
  type AppLocale,
  type Messages,
} from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import { getNoteTemplates, type NoteTemplate } from "@/lib/templates";
import { getTheme, THEME_LIST } from "@/lib/themes";
import type { DockSide, NoteSummary, ThemeId } from "@/lib/types";

type HubSection = "active" | "archive" | "trash";

function formatRelativeTime(
  iso: string,
  locale: AppLocale,
  t: Messages
): string {
  const diffSec = Math.max(
    0,
    Math.floor((Date.now() - Date.parse(iso)) / 1000)
  );
  if (diffSec < 60) return t.justNow;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return t.minAgo(diffMin);
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return t.hrAgo(diffHr);
  const diffDay = Math.floor(diffHr / 24);
  if (diffDay < 7) return t.dayAgo(diffDay);
  return new Date(iso).toLocaleDateString(locale === "en" ? "en-US" : "tr-TR", {
    day: "numeric",
    month: "short",
  });
}

export function HubApp() {
  const { locale, t, setLocale } = useAppLocale();
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  const [query, setQuery] = useState("");
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [section, setSection] = useState<HubSection>("active");
  const [hubColor, setHubColor] = useState<string>("amber");
  const [isThemePickerOpen, setIsThemePickerOpen] = useState(false);
  const [isTemplateMenuOpen, setIsTemplateMenuOpen] = useState(false);
  const [isPaletteOpen, setIsPaletteOpen] = useState(false);
  const [bulkOpacity, setBulkOpacity] = useState<number>(0.93);
  const [bulkFontScale, setBulkFontScale] = useState<number>(1.0);
  const [autostart, setAutostart] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [confirmEmptyTrash, setConfirmEmptyTrash] = useState(false);

  const searchRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const themePickerRef = useRef<HTMLDivElement>(null);
  const templateMenuRef = useRef<HTMLDivElement>(null);
  const toastTimerRef = useRef<number | null>(null);
  const confirmTimerRef = useRef<number | null>(null);
  const bulkOpacityTimerRef = useRef<number | null>(null);
  const refreshDebounceRef = useRef<number | null>(null);

  const hubTheme = getTheme(hubColor);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const armConfirmReset = useCallback(() => {
    if (confirmTimerRef.current) window.clearTimeout(confirmTimerRef.current);
    confirmTimerRef.current = window.setTimeout(() => {
      setConfirmDeleteId(null);
      setConfirmEmptyTrash(false);
    }, 3500);
  }, []);

  const refreshNotes = useCallback(async () => {
    try {
      const data = await stashApi.listNoteSummaries();
      setNotes(data);
    } catch (err) {
      console.error("Notlar yüklenemedi:", err);
    }
  }, []);

  const scheduleRefreshNotes = useCallback(() => {
    if (refreshDebounceRef.current) {
      window.clearTimeout(refreshDebounceRef.current);
    }
    refreshDebounceRef.current = window.setTimeout(() => {
      refreshDebounceRef.current = null;
      void refreshNotes();
    }, 300);
  }, [refreshNotes]);

  useEffect(() => {
    void refreshNotes();
    stashApi
      .getAutostartEnabled()
      .then(setAutostart)
      .catch(() => {});
    stashApi
      .getHubTheme()
      .then(setHubColor)
      .catch(() => {});

    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        void stashApi.revealCurrentWindow();
      });
    });

    let active = true;
    let unlisten: (() => void) | undefined;
    stashApi
      .onNotesChanged(() => {
        scheduleRefreshNotes();
      })
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      });

    return () => {
      active = false;
      unlisten?.();
      if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
      if (confirmTimerRef.current) window.clearTimeout(confirmTimerRef.current);
      if (bulkOpacityTimerRef.current) {
        window.clearTimeout(bulkOpacityTimerRef.current);
      }
      if (refreshDebounceRef.current) {
        window.clearTimeout(refreshDebounceRef.current);
      }
    };
  }, [refreshNotes, scheduleRefreshNotes]);

  // Close theme picker on outside click / Escape
  useEffect(() => {
    if (!isThemePickerOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        themePickerRef.current &&
        !themePickerRef.current.contains(e.target as Node)
      ) {
        setIsThemePickerOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setIsThemePickerOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [isThemePickerOpen]);

  // Close template menu on outside click / Escape
  useEffect(() => {
    if (!isTemplateMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        templateMenuRef.current &&
        !templateMenuRef.current.contains(e.target as Node)
      ) {
        setIsTemplateMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setIsTemplateMenuOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [isTemplateMenuOpen]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setIsPaletteOpen((o) => !o);
      } else if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
      } else if (e.ctrlKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        void stashApi.createNote().then(() => refreshNotes());
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [refreshNotes]);

  const counts = useMemo(() => {
    let active = 0;
    let archive = 0;
    let trash = 0;
    for (const n of notes) {
      if (n.deleted_at) trash++;
      else if (n.is_archived) archive++;
      else active++;
    }
    return { active, archive, trash };
  }, [notes]);

  const allTags = useMemo(() => {
    const set = new Set<string>();
    for (const n of notes) {
      if (n.deleted_at) continue;
      for (const t of n.tags ?? []) set.add(t);
    }
    return Array.from(set).sort();
  }, [notes]);

  useEffect(() => {
    if (selectedTag && !allTags.includes(selectedTag)) {
      setSelectedTag(null);
    }
  }, [selectedTag, allTags]);

  // Backend full-text search (SQLite FTS5); the local check below only covers the moment
  // before its first answer arrives
  const searchHits = useNoteSearch(query, notes);

  const filtered = useMemo(() => {
    const q = foldForMatch(query.trim().replace(/^#+/, ""));
    const selectedTagFold = selectedTag ? foldForMatch(selectedTag) : null;
    return notes.filter((n) => {
      if (section === "active" && (n.is_archived || n.deleted_at)) return false;
      if (section === "archive" && (!n.is_archived || n.deleted_at)) {
        return false;
      }
      if (section === "trash" && !n.deleted_at) return false;

      if (
        section !== "trash" &&
        selectedTagFold &&
        !(n.tags ?? []).some((tag) => foldForMatch(tag) === selectedTagFold)
      ) {
        return false;
      }

      if (!q) return true;
      const byTitleOrTag =
        foldForMatch(n.title).includes(q) ||
        (n.tags ?? []).some((tag) => foldForMatch(tag).includes(q));
      // A hidden note's text stays out of search, so a match cannot give it away
      if (n.window.is_obscured) return byTitleOrTag;
      if (searchHits) return searchHits.has(n.id);
      if (byTitleOrTag) return true;
      return n.tabs.some(
        (tab) =>
          foldForMatch(tab.title).includes(q) ||
          foldForMatch(tab.plain_text).includes(q)
      );
    });
  }, [notes, query, section, selectedTag, searchHits]);

  const templates = useMemo(() => getNoteTemplates(locale), [locale]);

  const handleCreateFromTemplate = async (template: NoteTemplate) => {
    setIsTemplateMenuOpen(false);
    setSection("active");
    await stashApi.createNote(template.build());
    await refreshNotes();
    showToast(t.toastTemplateCreated(template.name));
  };

  const [backingUp, setBackingUp] = useState(false);
  const handleBackupNow = async () => {
    setBackingUp(true);
    try {
      await stashApi.createBackupNow();
      showToast(t.toastBackupDone);
    } catch {
      showToast(t.toastBackupNowErr);
    } finally {
      setBackingUp(false);
    }
  };

  const handleOpenBackups = async () => {
    try {
      await stashApi.openBackupsFolder();
      showToast(t.toastBackupsOpened);
    } catch {
      showToast(t.toastBackupsErr);
    }
  };

  const handleSelectHubTheme = async (color: ThemeId) => {
    setHubColor(color);
    try {
      await stashApi.setHubTheme(color);
    } catch {
      // ignore
    }
  };

  const handleBulkOpacityChange = (nextOpacity: number) => {
    setBulkOpacity(nextOpacity);
    if (bulkOpacityTimerRef.current) {
      window.clearTimeout(bulkOpacityTimerRef.current);
    }
    bulkOpacityTimerRef.current = window.setTimeout(() => {
      void stashApi
        .applyBulkNoteStyle({ opacity: nextOpacity })
        .then(() => refreshNotes());
    }, 100);
  };

  const handleBulkFontScaleChange = (nextScale: number) => {
    const clamped = Math.min(1.75, Math.max(0.75, +nextScale.toFixed(2)));
    setBulkFontScale(clamped);
    void stashApi
      .applyBulkNoteStyle({ fontScale: clamped })
      .then((n) => {
        void refreshNotes();
        showToast(t.toastBulkFont(n, Math.round(clamped * 100)));
      });
  };

  const handleBulkDock = (side: DockSide | null) => {
    void stashApi.dockAllNotes(side).then((n) => {
      void refreshNotes();
      setIsThemePickerOpen(false);
      if (side === "left") showToast(t.toastBulkDockLeft(n));
      else if (side === "right") showToast(t.toastBulkDockRight(n));
      else if (side === "top") showToast(t.toastBulkDockTop(n));
      else showToast(t.toastBulkUndock(n));
    });
  };

  const handleToggleAutostart = async () => {
    try {
      const next = await stashApi.setAutostartEnabled(!autostart);
      setAutostart(next);
      showToast(next ? t.toastAutostartOn : t.toastAutostartOff);
    } catch {
      showToast(t.toastAutostartErr);
    }
  };

  const handleExport = async (format: "markdown" | "json") => {
    try {
      const target = await stashApi.exportNotes(format);
      showToast(t.toastExported(target));
    } catch {
      showToast(t.toastExportErr);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const count = await stashApi.importNotesJson(text);
      await refreshNotes();
      showToast(count > 0 ? t.toastImported(count) : t.toastImportUpToDate);
    } catch {
      showToast(t.toastImportErr);
    }
  };

  const handleEmptyTrashClick = () => {
    if (!confirmEmptyTrash) {
      setConfirmEmptyTrash(true);
      setConfirmDeleteId(null);
      armConfirmReset();
      return;
    }
    setConfirmEmptyTrash(false);
    void stashApi.emptyTrash().then((n) => {
      void refreshNotes();
      showToast(t.toastTrashEmptied(n));
    });
  };

  const handlePermanentDeleteClick = (id: string) => {
    if (confirmDeleteId !== id) {
      setConfirmDeleteId(id);
      setConfirmEmptyTrash(false);
      armConfirmReset();
      return;
    }
    setConfirmDeleteId(null);
    void stashApi.deletePermanently(id).then(() => {
      void refreshNotes();
      showToast(t.toastTrashEmptied(1));
    });
  };

  const cardBg = hubTheme.isDark
    ? "rgba(255, 255, 255, 0.038)"
    : "rgba(255, 255, 255, 0.62)";
  const controlBg = hubTheme.isDark
    ? "rgba(255, 255, 255, 0.05)"
    : "rgba(0, 0, 0, 0.045)";
  const footerBg = hubTheme.isDark
    ? "rgba(0, 0, 0, 0.24)"
    : `rgba(${hubTheme.headerRgb}, 0.55)`;

  return (
    <div
      className="relative flex h-full w-full flex-col overflow-hidden rounded-lg transition-colors duration-150"
      style={{
        backgroundColor: `rgba(${hubTheme.surfaceRgb}, 0.96)`,
        color: hubTheme.text,
        border: `1px solid ${hubTheme.border}`,
        boxShadow: hubTheme.isDark
          ? "inset 0 1px 0 rgba(255, 255, 255, 0.06)"
          : "inset 0 1px 0 rgba(255, 255, 255, 0.78)",
      }}
    >
      {/* Frameless Top Header */}
      <header
        onMouseDown={(e) => {
          if (e.button !== 0 || e.detail !== 1) return;
          // Only the bare header drags the window: never start a drag from controls
          // (e.g. the opacity / font-size sliders) or from inside an open popover.
          if (
            (e.target as HTMLElement).closest(
              "button, input, select, textarea, label, a, [data-no-drag]"
            )
          ) {
            return;
          }
          void stashApi.startWindowDragging();
        }}
        className="relative flex h-12 shrink-0 items-center justify-between border-b px-4 select-none"
        style={{
          borderColor: hubTheme.border,
          backgroundColor: `rgba(${hubTheme.headerRgb}, 0.45)`,
        }}
      >
        <div className="flex items-center gap-2.5">
          <img
            src={stashLogo}
            alt="Stash"
            width={24}
            height={24}
            draggable={false}
            className="h-6 w-6 shrink-0 select-none"
          />
          <span className="text-sm font-semibold tracking-tight">Stash</span>
          <span
            className="rounded-md px-1.5 py-0.5 text-[11px] font-medium"
            style={{
              backgroundColor: controlBg,
              color: hubTheme.muted,
            }}
          >
            {counts.active} {locale === "en" ? "active" : "aktif"}
          </span>
        </div>

        <div className="flex items-center gap-1">
          {/* Compact TR / EN Language Toggle */}
          <div
            role="group"
            aria-label={t.languageLabel}
            className="mr-0.5 flex items-center rounded-md p-0.5 text-[10.5px] font-semibold"
            style={{
              backgroundColor: controlBg,
              border: `1px solid ${hubTheme.border}`,
            }}
          >
            {(["tr", "en"] as const).map((code) => (
              <button
                key={code}
                type="button"
                onClick={() => void setLocale(code)}
                className="cursor-pointer rounded px-1.5 py-0.5 uppercase transition-colors"
                style={{
                  backgroundColor:
                    locale === code ? hubTheme.activeBg : "transparent",
                  color: locale === code ? hubTheme.accent : hubTheme.muted,
                }}
              >
                {code}
              </button>
            ))}
          </div>

          {/* Hub Main Theme Picker */}
          <div ref={themePickerRef} className="relative">
            <button
              type="button"
              onClick={() => setIsThemePickerOpen((o) => !o)}
              title={t.hubThemeTitle}
              className="flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2 text-xs font-medium transition-colors"
              style={{
                color: isThemePickerOpen ? hubTheme.accent : hubTheme.muted,
                backgroundColor: isThemePickerOpen
                  ? hubTheme.activeBg
                  : "transparent",
              }}
            >
              <span
                className="h-2.5 w-2.5 rounded-full"
                style={{ backgroundColor: hubTheme.accent }}
              />
              <Palette size={13} />
            </button>

            {isThemePickerOpen && (
              <div
                data-no-drag
                className="absolute right-0 top-9 z-50 w-60 rounded-xl p-3 shadow-xl select-none"
                style={{
                  backgroundColor: hubTheme.popoverBg,
                  border: `1px solid ${hubTheme.border}`,
                  color: hubTheme.text,
                  boxShadow: hubTheme.isDark
                    ? "0 14px 32px rgba(0,0,0,0.48)"
                    : "0 12px 28px rgba(15,23,42,0.14)",
                }}
              >
                {/* Hub-Only Color Theme */}
                <div className="mb-3">
                  <div
                    className="mb-2 text-[11px] font-medium uppercase tracking-wide"
                    style={{ color: hubTheme.muted }}
                  >
                    {t.hubMainColor}
                  </div>
                  <div className="grid grid-cols-4 gap-2">
                    {THEME_LIST.map((item) => {
                      const active = item.id === hubTheme.id;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          title={getThemeLabel(item.id, locale)}
                          onClick={() => void handleSelectHubTheme(item.id)}
                          className="flex h-7 w-full cursor-pointer items-center justify-center rounded-lg transition-transform duration-100 hover:scale-105"
                          style={{
                            backgroundColor: item.swatch,
                            border: active
                              ? `2px solid ${hubTheme.accent}`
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

                {/* Bulk Opacity for All Active Notes */}
                <div
                  className="mb-2.5 border-t pt-2.5"
                  style={{ borderColor: hubTheme.border }}
                >
                  <div className="mb-1 flex items-center justify-between text-[11px]">
                    <span className="font-medium" style={{ color: hubTheme.muted }}>
                      {t.bulkOpacity}
                    </span>
                    <span className="tabular-nums font-medium">
                      {Math.round(bulkOpacity * 100)}%
                    </span>
                  </div>
                  <input
                    type="range"
                    aria-label={t.bulkOpacity}
                    min={45}
                    max={100}
                    step={1}
                    value={Math.round(bulkOpacity * 100)}
                    onChange={(e) =>
                      handleBulkOpacityChange(Number(e.target.value) / 100)
                    }
                    className="stash-range w-full cursor-pointer"
                    style={{
                      color: hubTheme.accent,
                      background: hubTheme.isDark
                        ? "rgba(255,255,255,0.12)"
                        : "rgba(0,0,0,0.1)",
                    }}
                  />
                </div>

                {/* Bulk Font Size for All Active Notes */}
                <div
                  className="mb-2.5 border-t pt-2.5"
                  style={{ borderColor: hubTheme.border }}
                >
                  <div className="mb-1.5 flex items-center justify-between text-[11px]">
                    <span className="font-medium" style={{ color: hubTheme.muted }}>
                      {t.bulkFontSize}
                    </span>
                    <span className="tabular-nums font-medium">
                      {Math.round(bulkFontScale * 100)}%
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() =>
                        handleBulkFontScaleChange(bulkFontScale - 0.1)
                      }
                      className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
                      style={{ backgroundColor: hubTheme.hoverBg }}
                      title={t.bulkDecreaseFont}
                    >
                      <Minus size={12} />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkFontScaleChange(1)}
                      className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
                      style={{ backgroundColor: hubTheme.hoverBg }}
                      title={t.resetFont}
                    >
                      <RotateCcw size={11} />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        handleBulkFontScaleChange(bulkFontScale + 0.1)
                      }
                      className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
                      style={{ backgroundColor: hubTheme.hoverBg }}
                      title={t.bulkIncreaseFont}
                    >
                      <Plus size={12} />
                    </button>
                  </div>
                </div>

                {/* Bulk Edge Docking for All Open Notes */}
                <div
                  className="border-t pt-2.5"
                  style={{ borderColor: hubTheme.border }}
                >
                  <div
                    className="mb-1.5 text-[11px] font-medium"
                    style={{ color: hubTheme.muted }}
                  >
                    {t.bulkDockAll}
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    <button
                      type="button"
                      onClick={() => handleBulkDock("left")}
                      className="flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1.5 text-[11px] font-medium transition-colors"
                      style={{
                        backgroundColor: hubTheme.hoverBg,
                        color: hubTheme.text,
                      }}
                    >
                      <PanelLeft size={12} />
                      {locale === "en" ? "Left" : "Sol"}
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkDock("right")}
                      className="flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1.5 text-[11px] font-medium transition-colors"
                      style={{
                        backgroundColor: hubTheme.hoverBg,
                        color: hubTheme.text,
                      }}
                    >
                      {locale === "en" ? "Right" : "Sağ"}
                      <PanelRight size={12} />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkDock("top")}
                      className="flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1.5 text-[11px] font-medium transition-colors"
                      style={{
                        backgroundColor: hubTheme.hoverBg,
                        color: hubTheme.text,
                      }}
                    >
                      <PanelTop size={12} />
                      {locale === "en" ? "Top" : "Üst"}
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkDock(null)}
                      className="flex cursor-pointer items-center justify-center rounded-lg py-1.5 text-[11px] font-medium transition-colors"
                      style={{
                        backgroundColor: hubTheme.hoverBg,
                        color: hubTheme.muted,
                      }}
                      title={t.bulkUndock}
                    >
                      {t.bulkUndock}
                    </button>
                  </div>
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={() => void stashApi.minimizeCurrentWindow()}
            title={t.minimize}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{ color: hubTheme.muted }}
          >
            <Minus size={14} />
          </button>
          <button
            type="button"
            onClick={() => void stashApi.closeCurrentWindow()}
            title={t.close}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-red-500/20 hover:text-red-500"
            style={{ color: hubTheme.muted }}
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {/* Toolbar: Search, Sections, Window Actions, New Note */}
      <div
        className="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-3"
        style={{ borderColor: hubTheme.border }}
      >
        <div className="relative min-w-[200px] max-w-xs flex-1">
          <Search
            size={14}
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2"
            style={{ color: hubTheme.muted }}
          />
          <input
            ref={searchRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.hubSearchPlaceholder}
            className="h-8 w-full rounded-lg pl-8 pr-3 text-xs outline-none transition-colors placeholder:opacity-60"
            style={{
              backgroundColor: controlBg,
              color: hubTheme.text,
              border: `1px solid ${hubTheme.border}`,
            }}
          />
        </div>

        <div className="ml-auto flex flex-wrap items-center justify-end gap-2">
          {/* Section Switcher */}
          <div
            className="flex items-center rounded-lg p-0.5 text-xs"
            style={{
              backgroundColor: controlBg,
              border: `1px solid ${hubTheme.border}`,
            }}
          >
            {(
              [
                ["active", t.sectionNotes(counts.active)],
                ["archive", t.sectionArchive(counts.archive)],
                ["trash", t.sectionTrash(counts.trash)],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => {
                  setSection(key);
                  if (key === "trash") setSelectedTag(null);
                  setConfirmDeleteId(null);
                  setConfirmEmptyTrash(false);
                }}
                className="cursor-pointer rounded-md px-2.5 py-1 font-medium transition-colors"
                style={{
                  backgroundColor:
                    section === key ? hubTheme.activeBg : "transparent",
                  color: section === key ? hubTheme.text : hubTheme.muted,
                }}
              >
                {label}
              </button>
            ))}
          </div>

          {section === "trash" && counts.trash > 0 && (
            <button
              type="button"
              onClick={handleEmptyTrashClick}
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-lg px-2.5 text-xs font-medium transition-colors"
              style={{
                backgroundColor: confirmEmptyTrash
                  ? "#DC2626"
                  : "rgba(239, 68, 68, 0.14)",
                color: confirmEmptyTrash ? "#FFFFFF" : "#EF4444",
              }}
            >
              <Trash2 size={13} />
              {confirmEmptyTrash ? t.confirmEmptyTrash : t.emptyTrash}
            </button>
          )}

          {section === "active" && (
            <>
              <button
                type="button"
                onClick={() =>
                  void stashApi.showAllNotes().then(() => refreshNotes())
                }
                title={t.showAllNotes}
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg transition-colors"
                style={{
                  backgroundColor: controlBg,
                  color: hubTheme.muted,
                  border: `1px solid ${hubTheme.border}`,
                }}
              >
                <Eye size={14} />
              </button>
              <button
                type="button"
                onClick={() => void stashApi.hideAllNotes()}
                title={t.hideAllNotes}
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg transition-colors"
                style={{
                  backgroundColor: controlBg,
                  color: hubTheme.muted,
                  border: `1px solid ${hubTheme.border}`,
                }}
              >
                <EyeOff size={14} />
              </button>
            </>
          )}

          <div ref={templateMenuRef} className="relative flex items-center">
            <button
              type="button"
              onClick={() => {
                setSection("active");
                void stashApi.createNote().then(() => refreshNotes());
              }}
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-l-lg px-3 text-xs font-semibold transition-opacity hover:opacity-90"
              style={{
                backgroundColor: hubTheme.accent,
                color: "#FFFFFF",
              }}
            >
              <Plus size={14} strokeWidth={2.4} />
              {t.newNoteBtn}
            </button>
            <button
              type="button"
              title={t.templateMenuTooltip}
              aria-expanded={isTemplateMenuOpen}
              onClick={() => setIsTemplateMenuOpen((o) => !o)}
              className="flex h-8 w-7 cursor-pointer items-center justify-center rounded-r-lg border-l border-white/25 transition-opacity hover:opacity-90"
              style={{
                backgroundColor: hubTheme.accent,
                color: "#FFFFFF",
              }}
            >
              <ChevronDown size={13} />
            </button>

            {isTemplateMenuOpen && (
              <div
                className="absolute right-0 top-9 z-40 w-60 rounded-xl p-1.5 shadow-2xl"
                style={{
                  backgroundColor: hubTheme.popoverBg,
                  border: `1px solid ${hubTheme.border}`,
                  color: hubTheme.text,
                  boxShadow: hubTheme.isDark
                    ? "0 16px 36px rgba(0, 0, 0, 0.52)"
                    : "0 14px 32px rgba(15, 23, 42, 0.16)",
                }}
              >
                <div
                  className="px-2 pb-1 pt-1 text-[10px] font-semibold uppercase tracking-wider"
                  style={{ color: hubTheme.muted }}
                >
                  {t.templatesHeading}
                </div>
                {templates.map((tpl) => (
                  <button
                    key={tpl.id}
                    type="button"
                    onClick={() => void handleCreateFromTemplate(tpl)}
                    className="flex w-full cursor-pointer items-start gap-2 rounded-lg px-2 py-1.5 text-left transition-colors"
                    onMouseEnter={(e) => {
                      e.currentTarget.style.backgroundColor = hubTheme.hoverBg;
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.backgroundColor = "transparent";
                    }}
                  >
                    <span
                      className="mt-1 h-2 w-2 shrink-0 rounded-full"
                      style={{ backgroundColor: getTheme(tpl.color).accent }}
                    />
                    <span className="min-w-0">
                      <span className="block text-xs font-medium">
                        {tpl.name}
                      </span>
                      <span
                        className="block truncate text-[10.5px]"
                        style={{ color: hubTheme.muted }}
                      >
                        {tpl.description}
                      </span>
                    </span>
                  </button>
                ))}
                <div
                  className="my-1 border-t"
                  style={{ borderColor: hubTheme.border }}
                />
                <button
                  type="button"
                  onClick={() => {
                    setIsTemplateMenuOpen(false);
                    setSection("active");
                    void stashApi
                      .captureClipboardNote()
                      .then(() => refreshNotes());
                  }}
                  className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-xs font-medium transition-colors"
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = hubTheme.hoverBg;
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = "transparent";
                  }}
                >
                  <span className="flex items-center gap-2">
                    <ClipboardPaste size={13} style={{ color: hubTheme.accent }} />
                    {t.actClipboardNote}
                  </span>
                  <span
                    className="text-[10px]"
                    style={{ color: hubTheme.muted }}
                  >
                    Alt+Shift+V
                  </span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Optional Tag Filter Strip (visible when notes have tags) */}
      {allTags.length > 0 && section !== "trash" && (
        <div
          className="flex shrink-0 items-center gap-1.5 overflow-x-auto border-b px-5 py-2 select-none"
          style={{ borderColor: hubTheme.border }}
        >
          <button
            type="button"
            onClick={() => setSelectedTag(null)}
            className="shrink-0 cursor-pointer rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors"
            style={{
              backgroundColor:
                selectedTag === null ? hubTheme.activeBg : controlBg,
              color: selectedTag === null ? hubTheme.text : hubTheme.muted,
            }}
          >
            {t.tagFilterAll}
          </button>
          {allTags.map((tag) => {
            const active = selectedTag === tag;
            return (
              <button
                key={tag}
                type="button"
                onClick={() => setSelectedTag(active ? null : tag)}
                className="inline-flex shrink-0 cursor-pointer items-center gap-0.5 rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors"
                style={{
                  backgroundColor: active ? hubTheme.activeBg : controlBg,
                  color: active ? hubTheme.accent : hubTheme.muted,
                }}
              >
                <Hash size={10} />
                {tag}
              </button>
            );
          })}
        </div>
      )}

      {/* Notes Card Grid */}
      <main className="stash-scroll min-h-0 flex-1 overflow-y-auto p-5">
        {filtered.length === 0 ? (
          <div
            className="flex h-full flex-col items-center justify-center gap-2 text-center"
            style={{ color: hubTheme.muted }}
          >
            <StickyNote size={28} className="opacity-35" />
            <p className="text-sm font-medium" style={{ color: hubTheme.text }}>
              {query.trim()
                ? t.emptySearch
                : section === "archive"
                  ? t.emptyArchive
                  : section === "trash"
                    ? t.emptyTrashText
                    : t.emptyActive}
            </p>
            {section === "active" && !query.trim() && (
              <p className="text-xs">{t.emptyActiveHint}</p>
            )}
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {filtered.map((item) => {
              const cardTheme = getTheme(item.color);
              const hasReminder = Boolean(
                item.reminder_at && !item.reminder_notified
              );
              const isConfirmingDelete = confirmDeleteId === item.id;

              return (
                <div
                  key={item.id}
                  onClick={() => {
                    if (section === "trash") return;
                    void stashApi.openNote(item.id).then(() => refreshNotes());
                  }}
                  className={`group relative flex h-48 flex-col justify-between overflow-hidden rounded-xl p-3.5 transition-colors duration-150 ${
                    section === "trash" ? "cursor-default" : "cursor-pointer"
                  }`}
                  style={{
                    backgroundColor: cardBg,
                    borderTop: `1px solid ${hubTheme.border}`,
                    borderRight: `1px solid ${hubTheme.border}`,
                    borderBottom: `1px solid ${hubTheme.border}`,
                    borderLeft: `3px solid ${cardTheme.accent}`,
                  }}
                >
                  <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                    <div className="mb-1.5 flex shrink-0 items-center justify-between gap-2">
                      <h3
                        className="truncate text-[13px] font-semibold"
                        style={{ color: item.title_color || hubTheme.text }}
                      >
                        {item.title.trim() || t.untitledNote}
                      </h3>
                      <div
                        className="flex shrink-0 items-center gap-1.5"
                        style={{ color: hubTheme.muted }}
                      >
                        {item.checklist_total > 0 && (
                          <span
                            title={t.tasksTooltip(
                              item.checklist_done,
                              item.checklist_total
                            )}
                            className="inline-flex items-center gap-0.5 tabular-nums text-[10px] font-medium"
                            style={{
                              color:
                                item.checklist_done === item.checklist_total
                                  ? "#10B981"
                                  : hubTheme.muted,
                            }}
                          >
                            <CheckSquare size={10} />
                            {item.checklist_done}/{item.checklist_total}
                          </span>
                        )}
                        {item.tab_count > 1 && (
                          <span
                            title={t.tabsTooltip(item.tab_count)}
                            className="inline-flex items-center gap-0.5 text-[10px]"
                          >
                            <Layers size={10} />
                            {item.tab_count}
                          </span>
                        )}
                        {hasReminder && (
                          <Bell size={11} style={{ color: cardTheme.accent }} />
                        )}
                        {item.window.is_pinned && (
                          <Pin size={11} style={{ color: cardTheme.accent }} />
                        )}
                        {item.window.is_locked && <Lock size={11} />}
                        {item.window.dock_side && (
                          <PanelLeft
                            size={11}
                            style={{ color: cardTheme.accent }}
                          />
                        )}
                      </div>
                    </div>

                    {item.window.is_obscured ? (
                      <div
                        data-testid="hub-obscured-preview"
                        className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-hidden pt-0.5 text-xs"
                        style={{ color: hubTheme.muted }}
                      >
                        {[92, 76, 48].map((width) => (
                          <span
                            key={width}
                            aria-hidden
                            className="block h-2 rounded-full"
                            style={{ width: `${width}%`, backgroundColor: hubTheme.muted, opacity: 0.16 }}
                          />
                        ))}
                        <span className="mt-0.5 inline-flex items-center gap-1.5 text-[11px] font-medium">
                          <EyeOff size={11} />
                          {t.obscuredPreview}
                        </span>
                      </div>
                    ) : (
                      <NoteCardPreview
                        note={item}
                        emptyLabel={t.emptyNotePreview}
                        colors={{
                          text: hubTheme.text,
                          muted: hubTheme.muted,
                          accent: cardTheme.accent,
                          codeBg: controlBg,
                        }}
                      />
                    )}

                    {(item.tags?.length ?? 0) > 0 && (
                      <div data-testid="hub-card-tags" className="mt-2 flex shrink-0 gap-1 overflow-hidden">
                        {(item.tags ?? []).slice(0, 3).map((tag) => (
                          <span
                            key={tag}
                            title={`#${tag}`}
                            className="inline-flex min-w-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-medium"
                            style={{
                              backgroundColor: controlBg,
                              color: hubTheme.muted,
                            }}
                          >
                            <Hash size={8} className="shrink-0" style={{ color: cardTheme.accent }} />
                            <span className="truncate">{tag}</span>
                          </span>
                        ))}
                      </div>
                    )}
                  </div>

                  <div
                    className="mt-2 flex shrink-0 items-center justify-between pt-2 text-[11px]"
                    style={{ color: hubTheme.muted }}
                  >
                    <div className="flex items-center gap-2">
                      {section === "active" && (
                        <span
                          className={`inline-block h-1.5 w-1.5 rounded-full ${
                            item.window.is_open
                              ? "bg-emerald-500"
                              : "opacity-35 bg-current"
                          }`}
                        />
                      )}
                      <span>{formatRelativeTime(item.updated_at, locale, t)}</span>
                    </div>

                    {/* Context-aware hover actions */}
                    <div
                      className={`flex items-center gap-1 transition-opacity ${
                        isConfirmingDelete
                          ? "opacity-100"
                          : "opacity-0 group-hover:opacity-100"
                      }`}
                      onClick={(e) => e.stopPropagation()}
                    >
                      {section === "active" && (
                        <>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .setArchived(item.id, true)
                                .then(() => refreshNotes())
                            }
                            title={t.archive}
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
                            style={{ color: hubTheme.muted }}
                          >
                            <Archive size={13} />
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .moveToTrash(item.id)
                                .then(() => refreshNotes())
                            }
                            title={t.moveToTrash}
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-red-500/15 hover:text-red-500"
                            style={{ color: hubTheme.muted }}
                          >
                            <Trash2 size={13} />
                          </button>
                        </>
                      )}

                      {section === "archive" && (
                        <>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .setArchived(item.id, false)
                                .then(() => refreshNotes())
                            }
                            title={t.unarchive}
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
                            style={{ color: hubTheme.muted }}
                          >
                            <ArchiveRestore size={13} />
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .moveToTrash(item.id)
                                .then(() => refreshNotes())
                            }
                            title={t.moveToTrash}
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-red-500/15 hover:text-red-500"
                            style={{ color: hubTheme.muted }}
                          >
                            <Trash2 size={13} />
                          </button>
                        </>
                      )}

                      {section === "trash" && (
                        <>
                          {!isConfirmingDelete && (
                            <button
                              type="button"
                              onClick={() =>
                                void stashApi
                                  .restoreFromTrash(item.id)
                                  .then(() => refreshNotes())
                              }
                              title={t.restoreFromTrash}
                              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-emerald-500 transition-colors hover:bg-emerald-500/15"
                            >
                              <RotateCcw size={13} />
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => handlePermanentDeleteClick(item.id)}
                            title={
                              isConfirmingDelete
                                ? t.confirmPermanentDelete
                                : t.deletePermanently
                            }
                            className={`flex h-6 cursor-pointer items-center justify-center gap-1 rounded-md transition-colors ${
                              isConfirmingDelete
                                ? "bg-red-600 px-2 text-[10px] font-semibold text-white"
                                : "w-6 text-red-500 hover:bg-red-500/20"
                            }`}
                          >
                            <Trash2 size={12} />
                            {isConfirmingDelete && t.deleteShortConfirm}
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </main>

      {/* Quiet Footer Bar: Autostart Toggle & Backup Actions */}
      <footer
        className="flex h-10 shrink-0 items-center justify-between border-t px-5 text-xs select-none"
        style={{
          borderColor: hubTheme.border,
          backgroundColor: footerBg,
          color: hubTheme.muted,
        }}
      >
        <div className="flex min-w-0 items-center gap-3">
        <button
          type="button"
          onClick={() => void handleToggleAutostart()}
          className="flex min-w-0 cursor-pointer items-center gap-2 transition-colors"
          style={{ color: hubTheme.muted }}
          title={t.autostartLabel}
        >
          <Power
            size={13}
            className={autostart ? "text-emerald-500" : "opacity-60"}
          />
          <span className="truncate">{t.autostartLabel}</span>
          <span
            className={`inline-flex h-4 w-7 shrink-0 items-center rounded-full p-0.5 transition-colors ${
              autostart ? "bg-emerald-500" : "bg-black/20"
            }`}
          >
            <span
              className={`h-3 w-3 rounded-full bg-white transition-transform ${
                autostart ? "translate-x-3" : "translate-x-0"
              }`}
            />
          </span>
        </button>
        <SyncPanel
          theme={hubTheme}
          t={t}
          formatAgo={(iso) => formatRelativeTime(iso, locale, t)}
          onToast={showToast}
        />
        </div>

        <div className="flex shrink-0 items-center gap-2 whitespace-nowrap">
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => void handleImportFile(e)}
          />
          <button
            type="button"
            onClick={() => void handleOpenBackups()}
            className="flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
            title={t.backupsTooltip}
          >
            <FolderArchive size={11} />
            {t.backupsBtn}
          </button>
          <button
            type="button"
            onClick={() => void handleBackupNow()}
            disabled={backingUp}
            className="flex cursor-pointer items-center rounded-md px-1.5 py-1 transition-colors disabled:cursor-default disabled:opacity-50"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
            title={t.backupNowTooltip}
            aria-label={t.backupNowTooltip}
          >
            <DatabaseBackup size={12} />
          </button>
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
            title={t.importTooltip}
          >
            <Upload size={11} />
            {t.importBtn}
          </button>
          <span className="text-[11px] opacity-40">·</span>
          <span className="text-[11px]">{t.exportPrefix}</span>
          <button
            type="button"
            onClick={() => void handleExport("markdown")}
            className="flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
          >
            <Download size={11} />
            Markdown
          </button>
          <button
            type="button"
            onClick={() => void handleExport("json")}
            className="flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
          >
            <Download size={11} />
            JSON
          </button>
        </div>
      </footer>

      {/* Subtle Toast Notification */}
      {toast && (
        <div
          className="pointer-events-none absolute bottom-12 left-1/2 -translate-x-1/2 rounded-lg px-3 py-1.5 text-xs font-medium shadow-lg"
          style={{
            backgroundColor: hubTheme.popoverBg,
            color: hubTheme.text,
            border: `1px solid ${hubTheme.border}`,
          }}
        >
          {toast}
        </div>
      )}
      <CommandPalette
        open={isPaletteOpen}
        theme={hubTheme}
        locale={locale}
        onChangeLocale={setLocale}
        onNoteCreated={() => void refreshNotes()}
        onClose={() => setIsPaletteOpen(false)}
      />
    </div>
  );
}
