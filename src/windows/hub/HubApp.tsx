import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Bell,
  Check,
  Download,
  Eye,
  EyeOff,
  Hash,
  Layers,
  Lock,
  Minus,
  Palette,
  PanelLeft,
  PanelRight,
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

import { stashApi } from "@/lib/tauri";
import { getTheme, THEME_LIST } from "@/lib/themes";
import type { DockSide, NoteRecord, ThemeId } from "@/lib/types";

type HubSection = "active" | "archive" | "trash";

function formatRelativeTime(iso: string): string {
  const diffSec = Math.max(
    0,
    Math.floor((Date.now() - Date.parse(iso)) / 1000)
  );
  if (diffSec < 60) return "Az önce";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin} dk önce`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr} sa önce`;
  const diffDay = Math.floor(diffHr / 24);
  if (diffDay < 7) return `${diffDay} gün önce`;
  return new Date(iso).toLocaleDateString("tr-TR", {
    day: "numeric",
    month: "short",
  });
}

function getPreviewText(note: NoteRecord): string {
  const activeTab =
    note.tabs.find((t) => t.id === note.active_tab_id) ?? note.tabs[0];
  if (activeTab?.plain_text.trim()) {
    return activeTab.plain_text.trim();
  }
  for (const tab of note.tabs) {
    if (tab.plain_text.trim()) return tab.plain_text.trim();
  }
  return "Boş not...";
}

export function HubApp() {
  const [notes, setNotes] = useState<NoteRecord[]>([]);
  const [query, setQuery] = useState("");
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [section, setSection] = useState<HubSection>("active");
  const [hubColor, setHubColor] = useState<string>("midnight");
  const [isThemePickerOpen, setIsThemePickerOpen] = useState(false);
  const [bulkOpacity, setBulkOpacity] = useState<number>(0.93);
  const [bulkFontScale, setBulkFontScale] = useState<number>(1.0);
  const [autostart, setAutostart] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [confirmEmptyTrash, setConfirmEmptyTrash] = useState(false);

  const searchRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const themePickerRef = useRef<HTMLDivElement>(null);
  const toastTimerRef = useRef<number | null>(null);
  const confirmTimerRef = useRef<number | null>(null);
  const bulkOpacityTimerRef = useRef<number | null>(null);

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
      const data = await stashApi.listNotes();
      setNotes(data);
    } catch (err) {
      console.error("Notlar yüklenemedi:", err);
    }
  }, []);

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

    let unlisten: (() => void) | undefined;
    stashApi
      .onNotesChanged(() => {
        void refreshNotes();
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      unlisten?.();
      if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
      if (confirmTimerRef.current) window.clearTimeout(confirmTimerRef.current);
      if (bulkOpacityTimerRef.current) {
        window.clearTimeout(bulkOpacityTimerRef.current);
      }
    };
  }, [refreshNotes]);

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

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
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

  const filtered = useMemo(() => {
    const q = query.trim().replace(/^#+/, "").toLowerCase();
    return notes.filter((n) => {
      if (section === "active" && (n.is_archived || n.deleted_at)) return false;
      if (section === "archive" && (!n.is_archived || n.deleted_at)) {
        return false;
      }
      if (section === "trash" && !n.deleted_at) return false;

      if (selectedTag && !(n.tags ?? []).includes(selectedTag)) return false;

      if (!q) return true;
      if (n.title.toLowerCase().includes(q)) return true;
      if ((n.tags ?? []).some((t) => t.toLowerCase().includes(q))) return true;
      return n.tabs.some(
        (t) =>
          t.title.toLowerCase().includes(q) ||
          t.plain_text.toLowerCase().includes(q)
      );
    });
  }, [notes, query, section, selectedTag]);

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
        showToast(`${n} notun yazı boyutu %${Math.round(clamped * 100)} yapıldı`);
      });
  };

  const handleBulkDock = (side: DockSide | null) => {
    void stashApi.dockAllNotes(side).then((n) => {
      void refreshNotes();
      setIsThemePickerOpen(false);
      if (side === "left") showToast(`${n} açık not sol kenara sabitlendi`);
      else if (side === "right") showToast(`${n} açık not sağ kenara sabitlendi`);
      else showToast(`${n} sabitli not serbest bırakıldı`);
    });
  };

  const handleToggleAutostart = async () => {
    try {
      const next = await stashApi.setAutostartEnabled(!autostart);
      setAutostart(next);
      showToast(
        next
          ? "Windows açılışında otomatik başlatma açıldı"
          : "Otomatik başlatma kapatıldı"
      );
    } catch {
      showToast("Autostart ayarı değiştirilemedi");
    }
  };

  const handleExport = async (format: "markdown" | "json") => {
    try {
      const target = await stashApi.exportNotes(format);
      showToast(`Dışa aktarıldı: ${target}`);
    } catch {
      showToast("Dışa aktarma başarısız oldu");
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
      showToast(
        count > 0
          ? `${count} not başarıyla içe aktarıldı`
          : "Güncellenecek daha yeni not bulunamadı"
      );
    } catch {
      showToast("Geçersiz JSON yedek dosyası");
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
      showToast(`${n} not kalıcı olarak silindi`);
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
      showToast("Not kalıcı olarak silindi");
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
      className="relative flex h-full w-full flex-col overflow-hidden rounded-xl transition-colors duration-150"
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
          if ((e.target as HTMLElement).closest("button")) return;
          void stashApi.startWindowDragging();
        }}
        className="relative flex h-12 shrink-0 items-center justify-between border-b px-4 select-none"
        style={{
          borderColor: hubTheme.border,
          backgroundColor: `rgba(${hubTheme.headerRgb}, 0.45)`,
        }}
      >
        <div className="flex items-center gap-2.5">
          <div
            className="flex h-6 w-6 items-center justify-center rounded-md"
            style={{
              backgroundColor: hubTheme.activeBg,
              color: hubTheme.accent,
            }}
          >
            <StickyNote size={14} />
          </div>
          <span className="text-sm font-semibold tracking-tight">Stash</span>
          <span
            className="rounded-md px-1.5 py-0.5 text-[11px] font-medium"
            style={{
              backgroundColor: controlBg,
              color: hubTheme.muted,
            }}
          >
            {counts.active} aktif
          </span>
        </div>

        <div className="flex items-center gap-1">
          {/* Hub Main Theme Picker */}
          <div ref={themePickerRef} className="relative">
            <button
              type="button"
              onClick={() => setIsThemePickerOpen((o) => !o)}
              title="Yönetici Ana Teması"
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
                    Yönetici Teması
                  </div>
                  <div className="grid grid-cols-4 gap-2">
                    {THEME_LIST.map((item) => {
                      const active = item.id === hubTheme.id;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          title={item.label}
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
                      Toplu Opaklık
                    </span>
                    <span className="tabular-nums font-medium">
                      {Math.round(bulkOpacity * 100)}%
                    </span>
                  </div>
                  <input
                    type="range"
                    aria-label="Toplu Opaklık"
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
                      Toplu Yazı Boyutu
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
                      title="Tüm Notları Küçült"
                    >
                      <Minus size={12} />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkFontScaleChange(1)}
                      className="flex h-6 flex-1 cursor-pointer items-center justify-center rounded-md transition-colors"
                      style={{ backgroundColor: hubTheme.hoverBg }}
                      title="Tüm Notları Sıfırla (100%)"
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
                      title="Tüm Notları Büyüt"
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
                    Tümünü Kenara Sabitle
                  </div>
                  <div className="grid grid-cols-3 gap-1.5">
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
                      Sol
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
                      Sağ
                      <PanelRight size={12} />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleBulkDock(null)}
                      className="flex cursor-pointer items-center justify-center rounded-lg py-1.5 text-[11px] font-medium transition-colors"
                      style={{
                        backgroundColor: hubTheme.hoverBg,
                        color: hubTheme.muted,
                      }}
                      title="Sabitli notları serbest bırak"
                    >
                      Çöz
                    </button>
                  </div>
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={() => void stashApi.minimizeCurrentWindow()}
            title="Küçült"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{ color: hubTheme.muted }}
          >
            <Minus size={14} />
          </button>
          <button
            type="button"
            onClick={() => void stashApi.closeCurrentWindow()}
            title="Kapat"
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
            placeholder="Tüm not ve sekmelerde ara... (Ctrl+F)"
            className="h-8 w-full rounded-lg pl-8 pr-3 text-xs outline-none transition-colors placeholder:opacity-60"
            style={{
              backgroundColor: controlBg,
              color: hubTheme.text,
              border: `1px solid ${hubTheme.border}`,
            }}
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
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
                ["active", `Notlar (${counts.active})`],
                ["archive", `Arşiv (${counts.archive})`],
                ["trash", `Çöp (${counts.trash})`],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => {
                  setSection(key);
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
              {confirmEmptyTrash ? "Emin misin? Onayla" : "Çöpü Boşalt"}
            </button>
          )}

          {section === "active" && (
            <>
              <button
                type="button"
                onClick={() =>
                  void stashApi.showAllNotes().then(() => refreshNotes())
                }
                title="Tüm Notları Göster"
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
                title="Tüm Notları Gizle"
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

          <button
            type="button"
            onClick={() => {
              setSection("active");
              void stashApi.createNote().then(() => refreshNotes());
            }}
            className="flex h-8 cursor-pointer items-center gap-1.5 rounded-lg px-3 text-xs font-semibold transition-opacity hover:opacity-90"
            style={{
              backgroundColor: hubTheme.accent,
              color: "#FFFFFF",
            }}
          >
            <Plus size={14} strokeWidth={2.4} />
            Yeni Not
          </button>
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
            Tümü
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
                ? "Aramanla eşleşen not bulunamadı"
                : section === "archive"
                  ? "Arşivlenmiş not yok"
                  : section === "trash"
                    ? "Çöp kutusu boş"
                    : "Henüz aktif not yok"}
            </p>
            {section === "active" && !query.trim() && (
              <p className="text-xs">
                Her yerden Ctrl+Shift+N ile yeni bir yapışkan not açabilirsin.
              </p>
            )}
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {filtered.map((item) => {
              const cardTheme = getTheme(item.color);
              const preview = getPreviewText(item);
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
                  className={`group relative flex h-44 flex-col justify-between overflow-hidden rounded-xl p-3.5 transition-colors duration-150 ${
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
                  <div className="min-h-0 flex-1 overflow-hidden">
                    <div className="mb-1.5 flex items-center justify-between gap-2">
                      <h3
                        className="truncate text-[13px] font-semibold"
                        style={{ color: item.title_color || hubTheme.text }}
                      >
                        {item.title.trim() || "Başlıksız Not"}
                      </h3>
                      <div
                        className="flex shrink-0 items-center gap-1.5"
                        style={{ color: hubTheme.muted }}
                      >
                        {item.tabs.length > 1 && (
                          <span
                            title={`${item.tabs.length} sekme`}
                            className="inline-flex items-center gap-0.5 text-[10px]"
                          >
                            <Layers size={10} />
                            {item.tabs.length}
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

                    <p
                      className="line-clamp-3 whitespace-pre-wrap text-xs leading-relaxed"
                      style={{ color: hubTheme.muted }}
                    >
                      {preview}
                    </p>

                    {(item.tags?.length ?? 0) > 0 && (
                      <div className="mt-2 flex flex-wrap gap-1">
                        {(item.tags ?? []).slice(0, 3).map((tag) => (
                          <span
                            key={tag}
                            className="inline-flex items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-medium"
                            style={{
                              backgroundColor: controlBg,
                              color: hubTheme.muted,
                            }}
                          >
                            <Hash size={8} style={{ color: cardTheme.accent }} />
                            {tag}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>

                  <div
                    className="mt-2 flex items-center justify-between pt-2 text-[11px]"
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
                      <span>{formatRelativeTime(item.updated_at)}</span>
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
                            title="Arşivle"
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
                            title="Çöp Kutusuna Taşı"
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
                            title="Arşivden Çıkar"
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
                            title="Çöp Kutusuna Taşı"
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
                              title="Geri Yükle"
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
                                ? "Kalıcı silmeyi onayla"
                                : "Kalıcı Olarak Sil"
                            }
                            className={`flex h-6 cursor-pointer items-center justify-center gap-1 rounded-md transition-colors ${
                              isConfirmingDelete
                                ? "bg-red-600 px-2 text-[10px] font-semibold text-white"
                                : "w-6 text-red-500 hover:bg-red-500/20"
                            }`}
                          >
                            <Trash2 size={12} />
                            {isConfirmingDelete && "Sil?"}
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
        <button
          type="button"
          onClick={() => void handleToggleAutostart()}
          className="flex cursor-pointer items-center gap-2 transition-colors"
          style={{ color: hubTheme.muted }}
        >
          <Power
            size={13}
            className={autostart ? "text-emerald-500" : "opacity-60"}
          />
          <span>Windows ile otomatik başlat</span>
          <span
            className={`inline-flex h-4 w-7 items-center rounded-full p-0.5 transition-colors ${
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

        <div className="flex items-center gap-2">
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => void handleImportFile(e)}
          />
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors"
            style={{ backgroundColor: controlBg, color: hubTheme.text }}
            title="JSON yedeğinden notları geri yükle"
          >
            <Upload size={11} />
            İçe Aktar
          </button>
          <span className="text-[11px] opacity-40">·</span>
          <span className="text-[11px]">Dışa aktar:</span>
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
    </div>
  );
}
