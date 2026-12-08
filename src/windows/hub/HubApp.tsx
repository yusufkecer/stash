import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Bell,
  Download,
  Eye,
  EyeOff,
  Layers,
  Lock,
  Minus,
  PanelLeft,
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
import { getTheme } from "@/lib/themes";
import type { NoteRecord } from "@/lib/types";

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
  const [section, setSection] = useState<HubSection>("active");
  const [autostart, setAutostart] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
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
    };
  }, [refreshNotes]);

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

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return notes.filter((n) => {
      if (section === "active" && (n.is_archived || n.deleted_at)) return false;
      if (section === "archive" && (!n.is_archived || n.deleted_at)) return false;
      if (section === "trash" && !n.deleted_at) return false;

      if (!q) return true;
      if (n.title.toLowerCase().includes(q)) return true;
      return n.tabs.some(
        (t) =>
          t.title.toLowerCase().includes(q) ||
          t.plain_text.toLowerCase().includes(q)
      );
    });
  }, [notes, query, section]);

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
      showToast(`${count} not başarıyla içe aktarıldı`);
    } catch {
      showToast("Geçersiz JSON yedek dosyası");
    }
  };

  return (
    <div
      className="relative flex h-full w-full flex-col overflow-hidden rounded-xl text-[#ECEFF4]"
      style={{
        backgroundColor: "rgba(20, 22, 28, 0.95)",
        border: "1px solid rgba(255, 255, 255, 0.09)",
        boxShadow: "inset 0 1px 0 rgba(255, 255, 255, 0.06)",
      }}
    >
      {/* Frameless Top Header */}
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-center justify-between border-b px-4 select-none"
        style={{ borderColor: "rgba(255, 255, 255, 0.07)" }}
      >
        <div data-tauri-drag-region className="flex items-center gap-2.5">
          <div className="flex h-6 w-6 items-center justify-center rounded-md bg-[#F0B44C]/15 text-[#F0B44C]">
            <StickyNote size={14} />
          </div>
          <span
            data-tauri-drag-region
            className="text-sm font-semibold tracking-tight"
          >
            Stash
          </span>
          <span
            data-tauri-drag-region
            className="rounded-md bg-white/[0.05] px-1.5 py-0.5 text-[11px] font-medium text-[#8E95A9]"
          >
            {counts.active} aktif
          </span>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => void stashApi.minimizeCurrentWindow()}
            title="Küçült"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <Minus size={14} />
          </button>
          <button
            type="button"
            onClick={() => void stashApi.closeCurrentWindow()}
            title="Kapat"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-red-500/20 hover:text-red-400"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {/* Toolbar: Search, Sections, Window Actions, New Note */}
      <div
        className="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-3"
        style={{ borderColor: "rgba(255, 255, 255, 0.06)" }}
      >
        <div className="relative min-w-[200px] max-w-xs flex-1">
          <Search
            size={14}
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[#7A8296]"
          />
          <input
            ref={searchRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Tüm not ve sekmelerde ara... (Ctrl+F)"
            className="h-8 w-full rounded-lg bg-white/[0.05] pl-8 pr-3 text-xs text-white outline-none transition-colors placeholder:text-[#6E768A] focus:bg-white/[0.08]"
            style={{ border: "1px solid rgba(255, 255, 255, 0.08)" }}
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {/* Section Switcher */}
          <div
            className="flex items-center rounded-lg bg-white/[0.04] p-0.5 text-xs"
            style={{ border: "1px solid rgba(255, 255, 255, 0.06)" }}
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
                onClick={() => setSection(key)}
                className={`cursor-pointer rounded-md px-2.5 py-1 font-medium transition-colors ${
                  section === key
                    ? "bg-white/[0.11] text-white"
                    : "text-[#8E95A9] hover:text-white"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          {section === "trash" && counts.trash > 0 && (
            <button
              type="button"
              onClick={() =>
                void stashApi.emptyTrash().then((n) => {
                  void refreshNotes();
                  showToast(`${n} not kalıcı olarak silindi`);
                })
              }
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-lg bg-red-500/15 px-2.5 text-xs font-medium text-red-400 transition-colors hover:bg-red-500/25"
            >
              <Trash2 size={13} />
              Çöpü Boşalt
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
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg bg-white/[0.05] text-[#A2A9BC] transition-colors hover:bg-white/[0.1] hover:text-white"
                style={{ border: "1px solid rgba(255, 255, 255, 0.07)" }}
              >
                <Eye size={14} />
              </button>
              <button
                type="button"
                onClick={() => void stashApi.hideAllNotes()}
                title="Tüm Notları Gizle"
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg bg-white/[0.05] text-[#A2A9BC] transition-colors hover:bg-white/[0.1] hover:text-white"
                style={{ border: "1px solid rgba(255, 255, 255, 0.07)" }}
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
            className="flex h-8 cursor-pointer items-center gap-1.5 rounded-lg bg-[#F0B44C] px-3 text-xs font-semibold text-[#181611] transition-colors hover:bg-[#F5C268]"
          >
            <Plus size={14} strokeWidth={2.4} />
            Yeni Not
          </button>
        </div>
      </div>

      {/* Notes Card Grid */}
      <main className="stash-scroll min-h-0 flex-1 overflow-y-auto p-5">
        {filtered.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[#7A8296]">
            <StickyNote size={28} className="opacity-35" />
            <p className="text-sm font-medium text-[#A2A9BC]">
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
              const theme = getTheme(item.color);
              const preview = getPreviewText(item);
              const hasReminder = Boolean(
                item.reminder_at && !item.reminder_notified
              );

              return (
                <div
                  key={item.id}
                  onClick={() => {
                    if (section === "trash") return;
                    void stashApi.openNote(item.id).then(() => refreshNotes());
                  }}
                  className={`group relative flex h-44 flex-col justify-between overflow-hidden rounded-xl p-3.5 transition-colors duration-150 ${
                    section === "trash"
                      ? "cursor-default"
                      : "cursor-pointer hover:bg-white/[0.07]"
                  }`}
                  style={{
                    backgroundColor: "rgba(255, 255, 255, 0.035)",
                    border: "1px solid rgba(255, 255, 255, 0.07)",
                    borderLeft: `3px solid ${theme.accent}`,
                  }}
                >
                  <div className="min-h-0 flex-1 overflow-hidden">
                    <div className="mb-1.5 flex items-center justify-between gap-2">
                      <h3 className="truncate text-[13px] font-semibold text-[#F1F3F8]">
                        {item.title.trim() || "Başlıksız Not"}
                      </h3>
                      <div className="flex shrink-0 items-center gap-1.5 text-[#8E95A9]">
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
                          <Bell size={11} style={{ color: theme.accent }} />
                        )}
                        {item.window.is_pinned && (
                          <Pin size={11} style={{ color: theme.accent }} />
                        )}
                        {item.window.is_locked && <Lock size={11} />}
                        {item.window.dock_side && (
                          <PanelLeft size={11} style={{ color: theme.accent }} />
                        )}
                      </div>
                    </div>

                    <p className="line-clamp-4 whitespace-pre-wrap text-xs leading-relaxed text-[#98A0B4]">
                      {preview}
                    </p>
                  </div>

                  <div className="mt-2 flex items-center justify-between pt-2 text-[11px] text-[#788096]">
                    <div className="flex items-center gap-2">
                      {section === "active" && (
                        <span
                          className={`inline-block h-1.5 w-1.5 rounded-full ${
                            item.window.is_open
                              ? "bg-emerald-400"
                              : "bg-[#555C70]"
                          }`}
                        />
                      )}
                      <span>{formatRelativeTime(item.updated_at)}</span>
                    </div>

                    {/* Context-aware hover actions */}
                    <div
                      className="flex items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100"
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
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-white/[0.1] hover:text-white"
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
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-red-500/15 hover:text-red-400"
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
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-white/[0.1] hover:text-white"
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
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[#8E95A9] transition-colors hover:bg-red-500/15 hover:text-red-400"
                          >
                            <Trash2 size={13} />
                          </button>
                        </>
                      )}

                      {section === "trash" && (
                        <>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .restoreFromTrash(item.id)
                                .then(() => refreshNotes())
                            }
                            title="Geri Yükle"
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-emerald-400 transition-colors hover:bg-emerald-500/15"
                          >
                            <RotateCcw size={13} />
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void stashApi
                                .deletePermanently(item.id)
                                .then(() => refreshNotes())
                            }
                            title="Kalıcı Olarak Sil"
                            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-red-400 transition-colors hover:bg-red-500/20"
                          >
                            <Trash2 size={13} />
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

      {/* Quiet Footer Bar: Autostart Toggle & Export Actions */}
      <footer
        className="flex h-10 shrink-0 items-center justify-between border-t px-5 text-xs text-[#8E95A9] select-none"
        style={{
          borderColor: "rgba(255, 255, 255, 0.07)",
          backgroundColor: "rgba(15, 17, 22, 0.55)",
        }}
      >
        <button
          type="button"
          onClick={() => void handleToggleAutostart()}
          className="flex cursor-pointer items-center gap-2 transition-colors hover:text-white"
        >
          <Power
            size={13}
            className={autostart ? "text-emerald-400" : "text-[#6E768A]"}
          />
          <span>Windows ile otomatik başlat</span>
          <span
            className={`inline-flex h-4 w-7 items-center rounded-full p-0.5 transition-colors ${
              autostart ? "bg-emerald-500/80" : "bg-white/15"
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
            className="flex cursor-pointer items-center gap-1 rounded-md bg-white/[0.05] px-2 py-1 text-[11px] font-medium text-[#C8CEDD] transition-colors hover:bg-white/[0.1] hover:text-white"
            title="JSON yedeğinden notları geri yükle"
          >
            <Upload size={11} />
            İçe Aktar
          </button>
          <span className="text-[11px] text-[#6E768A]">·</span>
          <span className="text-[11px] text-[#6E768A]">Dışa aktar:</span>
          <button
            type="button"
            onClick={() => void handleExport("markdown")}
            className="flex cursor-pointer items-center gap-1 rounded-md bg-white/[0.05] px-2 py-1 text-[11px] font-medium text-[#C8CEDD] transition-colors hover:bg-white/[0.1] hover:text-white"
          >
            <Download size={11} />
            Markdown
          </button>
          <button
            type="button"
            onClick={() => void handleExport("json")}
            className="flex cursor-pointer items-center gap-1 rounded-md bg-white/[0.05] px-2 py-1 text-[11px] font-medium text-[#C8CEDD] transition-colors hover:bg-white/[0.1] hover:text-white"
          >
            <Download size={11} />
            JSON
          </button>
        </div>
      </footer>

      {/* Subtle Toast Notification */}
      {toast && (
        <div
          className="pointer-events-none absolute bottom-12 left-1/2 -translate-x-1/2 rounded-lg px-3 py-1.5 text-xs font-medium text-white shadow-lg"
          style={{
            backgroundColor: "rgba(32, 36, 46, 0.96)",
            border: "1px solid rgba(255, 255, 255, 0.12)",
          }}
        >
          {toast}
        </div>
      )}
    </div>
  );
}
