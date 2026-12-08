import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Bell, Lock, X } from "lucide-react";

import { NoteEditor } from "@/components/editor/NoteEditor";
import { NoteTabsBar } from "@/components/note/NoteTabsBar";
import { NoteTagsBar } from "@/components/note/NoteTagsBar";
import { AppearancePopover } from "@/components/titlebar/AppearancePopover";
import { NoteTitlebar } from "@/components/titlebar/NoteTitlebar";
import { ReminderPopover } from "@/components/titlebar/ReminderPopover";
import { stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import type { DockSide, NoteRecord, ThemeId } from "@/lib/types";
import { SideNoteTab } from "./SideNoteTab";

function getNoteIdFromUrl(): string {
  const params = new URLSearchParams(window.location.search);
  return params.get("id") ?? "welcome-preview";
}

function formatReminderLabel(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const isToday =
    d.getDate() === now.getDate() &&
    d.getMonth() === now.getMonth() &&
    d.getFullYear() === now.getFullYear();

  const time = d.toLocaleTimeString("tr-TR", {
    hour: "2-digit",
    minute: "2-digit",
  });
  if (isToday) return `Bugün ${time}`;
  return `${d.toLocaleDateString("tr-TR", {
    day: "numeric",
    month: "short",
  })} ${time}`;
}

interface PendingSave {
  noteId: string;
  tabId: string;
  title: string;
  content: string;
  plainText: string;
}

export function NoteApp() {
  const noteIdRef = useRef<string>(getNoteIdFromUrl());
  const [note, setNote] = useState<NoteRecord | null>(null);
  const [title, setTitle] = useState("");
  const [isHovered, setIsHovered] = useState(false);
  const [isTitleFocused, setIsTitleFocused] = useState(false);
  const [isAddingTag, setIsAddingTag] = useState(false);
  const [allKnownTags, setAllKnownTags] = useState<string[]>([]);
  const [isAppearanceOpen, setIsAppearanceOpen] = useState(false);
  const [isReminderOpen, setIsReminderOpen] = useState(false);
  const [zoomToast, setZoomToast] = useState<number | null>(null);

  const saveTimerRef = useRef<number | null>(null);
  const opacityTimerRef = useRef<number | null>(null);
  const zoomToastTimerRef = useRef<number | null>(null);
  const pendingSaveRef = useRef<PendingSave | null>(null);
  const latestBodyRef = useRef<{
    tabId: string;
    content: string;
    plainText: string;
  } | null>(null);
  const lastLocalEditRef = useRef<number>(0);

  /**
   * Merge an incoming backend NoteRecord without clobbering unsaved local
   * body/title edits that haven't been flushed to SQLite yet.
   */
  const mergeServerNote = useCallback((incoming: NoteRecord) => {
    const pending = pendingSaveRef.current;
    const recentLocalEdit = Date.now() - lastLocalEditRef.current < 800;
    const latestBody = latestBodyRef.current;

    if (!pending && !recentLocalEdit) {
      setNote(incoming);
      setTitle(incoming.title);
      return;
    }

    setNote({
      ...incoming,
      title: pending ? pending.title : incoming.title,
      tabs: incoming.tabs.map((t) => {
        if (pending && t.id === pending.tabId) {
          return {
            ...t,
            content: pending.content,
            plain_text: pending.plainText,
          };
        }
        if (latestBody && t.id === latestBody.tabId) {
          return {
            ...t,
            content: latestBody.content,
            plain_text: latestBody.plainText,
          };
        }
        return t;
      }),
    });
  }, []);

  const flushPendingSave = useCallback(async () => {
    if (saveTimerRef.current) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const payload = pendingSaveRef.current;
    if (!payload) return;
    pendingSaveRef.current = null;
    try {
      await stashApi.updateTabContent({
        note_id: payload.noteId,
        tab_id: payload.tabId,
        note_title: payload.title,
        content: payload.content,
        plain_text: payload.plainText,
      });
    } catch (err) {
      console.error("Kaydetme hatası:", err);
    }
  }, []);

  // Load initial note & subscribe to backend updates
  useEffect(() => {
    let active = true;
    const id = noteIdRef.current;

    stashApi
      .getNote(id)
      .then((loaded) => {
        if (!active) return;
        noteIdRef.current = loaded.id;
        setNote(loaded);
        setTitle(loaded.title);
      })
      .catch((err) => {
        console.error("Not yüklenemedi:", err);
      });

    // Collect previously used tags across all notes for autocomplete suggestions
    const refreshTagSuggestions = () => {
      stashApi
        .listNotes()
        .then((all) => {
          if (!active) return;
          const set = new Set<string>();
          for (const item of all) {
            for (const t of item.tags ?? []) set.add(t);
          }
          setAllKnownTags(Array.from(set).sort());
        })
        .catch(() => {});
    };
    refreshTagSuggestions();

    let unlisten: (() => void) | undefined;
    let unlistenList: (() => void) | undefined;
    stashApi
      .onNoteUpdated((updated) => {
        if (updated.id !== noteIdRef.current) return;
        mergeServerNote(updated);
      })
      .then((fn) => {
        unlisten = fn;
      });
    stashApi
      .onNotesChanged(() => {
        refreshTagSuggestions();
      })
      .then((fn) => {
        unlistenList = fn;
      });

    const handleBeforeUnload = () => {
      void flushPendingSave();
    };
    window.addEventListener("beforeunload", handleBeforeUnload);

    return () => {
      active = false;
      unlisten?.();
      unlistenList?.();
      window.removeEventListener("beforeunload", handleBeforeUnload);
      void flushPendingSave();
      if (opacityTimerRef.current) window.clearTimeout(opacityTimerRef.current);
      if (zoomToastTimerRef.current) {
        window.clearTimeout(zoomToastTimerRef.current);
      }
    };
  }, [flushPendingSave, mergeServerNote]);

  const activeTab = useMemo(() => {
    if (!note || note.tabs.length === 0) return null;
    return (
      note.tabs.find((t) => t.id === note.active_tab_id) ?? note.tabs[0]
    );
  }, [note]);

  const scheduleSave = useCallback(
    (nextTitle: string, nextHtml: string, nextPlain: string, tabId: string) => {
      lastLocalEditRef.current = Date.now();
      pendingSaveRef.current = {
        noteId: noteIdRef.current,
        tabId,
        title: nextTitle,
        content: nextHtml,
        plainText: nextPlain,
      };
      if (saveTimerRef.current) {
        window.clearTimeout(saveTimerRef.current);
      }
      saveTimerRef.current = window.setTimeout(() => {
        void flushPendingSave();
      }, 240);
    },
    [flushPendingSave]
  );

  const showZoomFeedback = useCallback((scale: number) => {
    setZoomToast(Math.round(scale * 100));
    if (zoomToastTimerRef.current) {
      window.clearTimeout(zoomToastTimerRef.current);
    }
    zoomToastTimerRef.current = window.setTimeout(() => {
      setZoomToast(null);
    }, 1100);
  }, []);

  const handleFontScaleChange = useCallback(
    (nextScale: number) => {
      const clamped = Math.min(1.75, Math.max(0.75, +nextScale.toFixed(2)));
      setNote((prev) =>
        prev
          ? { ...prev, window: { ...prev.window, font_scale: clamped } }
          : prev
      );
      showZoomFeedback(clamped);
      void stashApi.updateStyle(noteIdRef.current, { font_scale: clamped });
    },
    [showZoomFeedback]
  );

  // Non-passive wheel listener for smooth Ctrl+Scroll zoom without triggering WebView2 zoom
  const fontScaleRef = useRef(1.0);
  fontScaleRef.current = note?.window.font_scale ?? 1.0;

  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const delta = e.deltaY < 0 ? 0.08 : -0.08;
      handleFontScaleChange(fontScaleRef.current + delta);
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, [handleFontScaleChange]);

  // Keyboard shortcuts inside note window (stable ref avoids re-binding per keystroke)
  const noteRef = useRef<NoteRecord | null>(null);
  noteRef.current = note;

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const current = noteRef.current;
      if (!current) return;
      if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        void stashApi.createNote();
      } else if (e.ctrlKey && e.key.toLowerCase() === "l") {
        e.preventDefault();
        void stashApi
          .setLocked(current.id, !current.window.is_locked)
          .then(mergeServerNote);
      } else if (e.ctrlKey && e.key.toLowerCase() === "m") {
        e.preventDefault();
        if (current.window.dock_side) return;
        void flushPendingSave().then(() =>
          stashApi
            .setCollapsed(current.id, !current.window.is_collapsed)
            .then(mergeServerNote)
        );
      } else if (e.ctrlKey && e.key === "0") {
        e.preventDefault();
        handleFontScaleChange(1.0);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [flushPendingSave, handleFontScaleChange, mergeServerNote]);

  if (!note || !activeTab) {
    return null;
  }

  const theme = getTheme(note.color);
  const {
    opacity,
    font_scale,
    is_pinned,
    is_locked,
    is_collapsed,
    dock_side,
  } = note.window;

  // Edge-Docked Side Note Mode
  if (dock_side) {
    return (
      <SideNoteTab
        theme={theme}
        title={title}
        opacity={opacity}
        side={dock_side}
        onUndock={() => {
          void stashApi.setDocked(note.id, null).then(setNote);
        }}
      />
    );
  }

  const handleSelectColor = (color: ThemeId) => {
    setNote((prev) => (prev ? { ...prev, color } : prev));
    void stashApi.updateStyle(note.id, { color });
  };

  const handleChangeTitleColor = (hex: string | null) => {
    setNote((prev) => (prev ? { ...prev, title_color: hex } : prev));
    if (hex) {
      void stashApi.updateStyle(note.id, { title_color: hex });
    } else {
      void stashApi.updateStyle(note.id, { clear_title_color: true });
    }
  };

  const handleUpdateTags = (nextTags: string[]) => {
    setNote((prev) => (prev ? { ...prev, tags: nextTags } : prev));
    void stashApi.updateNoteTags(note.id, nextTags).then(mergeServerNote);
  };

  const handleChangeOpacity = (nextOpacity: number) => {
    setNote((prev) =>
      prev
        ? { ...prev, window: { ...prev.window, opacity: nextOpacity } }
        : prev
    );
    if (opacityTimerRef.current) window.clearTimeout(opacityTimerRef.current);
    opacityTimerRef.current = window.setTimeout(() => {
      void stashApi.updateStyle(note.id, { opacity: nextOpacity });
    }, 120);
  };

  const handleDock = async (side: DockSide) => {
    await flushPendingSave();
    const updated = await stashApi.setDocked(note.id, side);
    setNote(updated);
  };

  const handleCloseNote = async () => {
    await flushPendingSave();
    await stashApi.closeNote(note.id);
  };

  const handleSelectTab = async (tabId: string) => {
    if (tabId === activeTab.id) return;
    await flushPendingSave();
    latestBodyRef.current = null;
    const updated = await stashApi.setActiveTab(note.id, tabId);
    setNote(updated);
  };

  const handleAddTab = async () => {
    await flushPendingSave();
    latestBodyRef.current = null;
    const updated = await stashApi.addNoteTab(note.id);
    setNote(updated);
  };

  const handleRenameTab = (tabId: string, newTitle: string) => {
    void stashApi.renameNoteTab(note.id, tabId, newTitle).then(mergeServerNote);
  };

  const handleDeleteTab = async (tabId: string) => {
    await flushPendingSave();
    latestBodyRef.current = null;
    const updated = await stashApi.deleteNoteTab(note.id, tabId);
    setNote(updated);
  };

  const hasActiveReminder = Boolean(note.reminder_at && !note.reminder_notified);

  return (
    <div
      data-testid="note-shell"
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      className="relative flex h-full w-full flex-col overflow-hidden rounded-xl transition-colors duration-150"
      style={{
        backgroundColor: `rgba(${theme.surfaceRgb}, ${opacity})`,
        color: theme.text,
        border: `1px solid ${theme.border}`,
        boxShadow: theme.isDark
          ? "inset 0 1px 0 rgba(255, 255, 255, 0.08)"
          : "inset 0 1px 0 rgba(255, 255, 255, 0.72)",
      }}
    >
      <NoteTitlebar
        theme={theme}
        title={title}
        isHovered={isHovered}
        isPinned={is_pinned}
        isLocked={is_locked}
        isCollapsed={is_collapsed}
        hasReminder={hasActiveReminder}
        isReminderOpen={isReminderOpen}
        isAppearanceOpen={isAppearanceOpen}
        onNewNote={() => void stashApi.createNote()}
        onOpenHub={() => void stashApi.openHub()}
        onTogglePin={() => {
          const next = !is_pinned;
          setNote((p) =>
            p ? { ...p, window: { ...p.window, is_pinned: next } } : p
          );
          void stashApi.setPinned(note.id, next).then(mergeServerNote);
        }}
        onToggleLock={() => {
          const next = !is_locked;
          setNote((p) =>
            p ? { ...p, window: { ...p.window, is_locked: next } } : p
          );
          void stashApi.setLocked(note.id, next).then(mergeServerNote);
        }}
        onToggleCollapse={() => {
          setIsAppearanceOpen(false);
          setIsReminderOpen(false);
          void flushPendingSave().then(() =>
            stashApi.setCollapsed(note.id, !is_collapsed).then(mergeServerNote)
          );
        }}
        onToggleReminder={() => {
          setIsAppearanceOpen(false);
          setIsReminderOpen((o) => !o);
        }}
        onToggleAppearance={() => {
          setIsReminderOpen(false);
          setIsAppearanceOpen((o) => !o);
        }}
        onClose={() => void handleCloseNote()}
      />

      {isReminderOpen && !is_collapsed && (
        <ReminderPopover
          theme={theme}
          reminderAt={note.reminder_at}
          onSetReminder={(iso) => {
            void stashApi.setReminder(note.id, iso).then(setNote);
          }}
          onClose={() => setIsReminderOpen(false)}
        />
      )}

      {isAppearanceOpen && !is_collapsed && (
        <AppearancePopover
          theme={theme}
          opacity={opacity}
          fontScale={font_scale}
          dockSide={dock_side}
          tabCount={note.tabs.length}
          isLocked={is_locked}
          onSelectColor={handleSelectColor}
          onChangeOpacity={handleChangeOpacity}
          onChangeFontScale={handleFontScaleChange}
          onDock={(side) => void handleDock(side)}
          onAddTab={() => void handleAddTab()}
          onArchive={() => {
            void flushPendingSave().then(() =>
              stashApi.setArchived(note.id, true)
            );
          }}
          onTrash={() => {
            void flushPendingSave().then(() => stashApi.moveToTrash(note.id));
          }}
          onClose={() => setIsAppearanceOpen(false)}
        />
      )}

      {/* Multi-Page Note Tabs (only visible when note has 2-3 tabs) */}
      {!is_collapsed && (
        <NoteTabsBar
          theme={theme}
          tabs={note.tabs}
          activeTabId={activeTab.id}
          isLocked={is_locked}
          onSelectTab={(id) => void handleSelectTab(id)}
          onAddTab={() => void handleAddTab()}
          onRenameTab={handleRenameTab}
          onDeleteTab={(id) => void handleDeleteTab(id)}
        />
      )}

      {/* Note Body */}
      {!is_collapsed && (
        <main className="flex min-h-0 flex-1 flex-col px-4 pb-2.5 pt-1.5">
          <input
            type="text"
            value={title}
            readOnly={is_locked}
            placeholder="Başlık..."
            onFocus={() => setIsTitleFocused(true)}
            onBlur={() => setIsTitleFocused(false)}
            onChange={(e) => {
              const val = e.target.value;
              setTitle(val);
              const body =
                latestBodyRef.current?.tabId === activeTab.id
                  ? latestBodyRef.current
                  : {
                      content: activeTab.content,
                      plainText: activeTab.plain_text,
                    };
              scheduleSave(val, body.content, body.plainText, activeTab.id);
            }}
            className="mb-1.5 w-full shrink-0 bg-transparent font-semibold tracking-tight outline-none placeholder:opacity-40"
            style={{
              fontSize: `${Math.round(16 * font_scale)}px`,
              lineHeight: 1.35,
              color: note.title_color || theme.text,
              cursor: is_locked ? "default" : "text",
            }}
          />

          <NoteEditor
            tabId={activeTab.id}
            noteTitle={title}
            initialContent={activeTab.content}
            theme={theme}
            fontScale={font_scale}
            isLocked={is_locked}
            showFormatBar={isHovered}
            isTitleFocused={isTitleFocused}
            titleColor={note.title_color ?? null}
            hasTags={(note.tags?.length ?? 0) > 0}
            onChangeTitleColor={handleChangeTitleColor}
            onToggleAddTag={() => setIsAddingTag((a) => !a)}
            onTrashNote={() => {
              void flushPendingSave().then(() => stashApi.moveToTrash(note.id));
            }}
            onChange={(html, plainText) => {
              latestBodyRef.current = {
                tabId: activeTab.id,
                content: html,
                plainText,
              };
              setNote((prev) =>
                prev
                  ? {
                      ...prev,
                      tabs: prev.tabs.map((t) =>
                        t.id === activeTab.id
                          ? { ...t, content: html, plain_text: plainText }
                          : t
                      ),
                    }
                  : prev
              );
              scheduleSave(title, html, plainText, activeTab.id);
            }}
          />

          <NoteTagsBar
            theme={theme}
            tags={note.tags ?? []}
            suggestions={allKnownTags}
            isLocked={is_locked}
            isAdding={isAddingTag}
            onStartAdding={() => setIsAddingTag(true)}
            onStopAdding={() => setIsAddingTag(false)}
            onUpdateTags={handleUpdateTags}
          />

          {/* Quiet status strip: active reminder, lock badge, or temporary zoom badge */}
          {(is_locked || hasActiveReminder || zoomToast !== null) && (
            <div className="mt-1.5 flex shrink-0 items-center justify-between gap-2 text-[11px] select-none">
              <div className="flex flex-wrap items-center gap-1.5">
                {is_locked && (
                  <span
                    className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 font-medium"
                    style={{
                      backgroundColor: theme.hoverBg,
                      color: theme.muted,
                    }}
                  >
                    <Lock size={10} />
                    Salt okunur
                  </span>
                )}
                {hasActiveReminder && note.reminder_at && (
                  <span
                    className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 font-medium"
                    style={{
                      backgroundColor: theme.activeBg,
                      color: theme.accent,
                    }}
                  >
                    <Bell size={10} />
                    {formatReminderLabel(note.reminder_at)}
                    <button
                      type="button"
                      title="Hatırlatıcıyı Kaldır"
                      onClick={() =>
                        void stashApi.setReminder(note.id, null).then(setNote)
                      }
                      className="ml-0.5 cursor-pointer opacity-70 hover:opacity-100"
                    >
                      <X size={10} />
                    </button>
                  </span>
                )}
              </div>

              {zoomToast !== null && (
                <span
                  className="tabular-nums rounded-md px-1.5 py-0.5 font-medium"
                  style={{
                    backgroundColor: theme.activeBg,
                    color: theme.accent,
                  }}
                >
                  {zoomToast}%
                </span>
              )}
            </div>
          )}
        </main>
      )}
    </div>
  );
}
