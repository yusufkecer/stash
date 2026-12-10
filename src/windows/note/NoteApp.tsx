import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Bell, Lock, X } from "lucide-react";

import {
  CommandPalette,
  type PaletteCustomAction,
} from "@/components/command/CommandPalette";
import { NoteEditor } from "@/components/editor/NoteEditor";
import { NoteTabsBar } from "@/components/note/NoteTabsBar";
import { NoteTagsBar } from "@/components/note/NoteTagsBar";
import { ObscuredCover } from "@/components/note/ObscuredCover";
import { ResizeHandles } from "@/components/note/ResizeHandles";
import { AppearancePopover } from "@/components/titlebar/AppearancePopover";
import { DockedNoteHeader } from "@/components/titlebar/DockedNoteHeader";
import { NoteTitlebar } from "@/components/titlebar/NoteTitlebar";
import { ReminderPopover } from "@/components/titlebar/ReminderPopover";
import { countChecklistProgress } from "@/lib/checklist";
import { useAppLocale, type AppLocale } from "@/lib/i18n";
import {
  isMacOS,
  isPrimaryModifier,
  isSecondaryClick,
  primaryShortcut,
} from "@/lib/platform";
import { hydrateLocalAssets, stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import type { DockSide, NoteRecord, NoteWindowState, ThemeId } from "@/lib/types";
import { useEdgeDockDrag } from "./useEdgeDockDrag";

function getNoteIdFromUrl(): string {
  const params = new URLSearchParams(window.location.search);
  return params.get("id") ?? "welcome-preview";
}

function formatReminderLabel(iso: string, locale: AppLocale, todayWord: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const isToday =
    d.getDate() === now.getDate() &&
    d.getMonth() === now.getMonth() &&
    d.getFullYear() === now.getFullYear();

  const bcp = locale === "en" ? "en-US" : "tr-TR";
  const time = d.toLocaleTimeString(bcp, {
    hour: "2-digit",
    minute: "2-digit",
  });
  if (isToday) return `${todayWord} ${time}`;
  return `${d.toLocaleDateString(bcp, {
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

/** Motion timings (ms); they match the animations in globals.css. */
const FOLD_MS = 190;
const UNFOLD_MS = 300;
const LIFT_MS = 150;
/** How long a docking note stays drawn as the free note Windows is fading out. */
const DOCK_FADE_MS = 300;

/**
 * Resolves once the window has taken its new size after a collapse (the pill) or an expand,
 * or after a short wait: the backend resizes it, and the page must not swap layouts before.
 */
function waitForWindowSize(pill: boolean, timeoutMs = 300): Promise<void> {
  return new Promise((resolve) => {
    let done = false;
    let frame = 0;
    const finish = () => {
      if (done) return;
      done = true;
      cancelAnimationFrame(frame);
      window.clearTimeout(timer);
      resolve();
    };
    // A window in the background may get its animation frames late or not at all: the
    // timer ends the wait on time regardless
    const timer = window.setTimeout(finish, timeoutMs);
    const check = () => {
      if (pill ? window.innerHeight <= 60 : window.innerHeight > 60) finish();
      else frame = requestAnimationFrame(check);
    };
    check();
  });
}

function prefersReducedMotion() {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

export function NoteApp() {
  const { locale, t, setLocale } = useAppLocale();
  const noteIdRef = useRef<string>(getNoteIdFromUrl());
  const [note, setNote] = useState<NoteRecord | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [title, setTitle] = useState("");
  const [isHovered, setIsHovered] = useState(false);
  const [isTitleFocused, setIsTitleFocused] = useState(false);
  const [isAddingTag, setIsAddingTag] = useState(false);
  const [allKnownTags, setAllKnownTags] = useState<string[]>([]);
  const [isAppearanceOpen, setIsAppearanceOpen] = useState(false);
  const [isReminderOpen, setIsReminderOpen] = useState(false);
  const [isSearchOpen, setIsSearchOpen] = useState(false);
  const isSearchOpenRef = useRef(isSearchOpen);
  isSearchOpenRef.current = isSearchOpen;
  const [isPaletteOpen, setIsPaletteOpen] = useState(false);
  const [externalRevision, setExternalRevision] = useState(0);
  const [zoomToast, setZoomToast] = useState<number | null>(null);
  // A docked note's window only exists while it is opened out beside its edge (its tucked
  // tab is drawn by the shared edge rail). "closing" plays the slide-out before tucking.
  // A docked note's opening: "hidden" (tucked, drawn invisible so a re-shown window never
  // flashes a stale frame), "in" (sliding out of its tab), "open", "closing" (sliding back)
  const [dockPhase, setDockPhase] = useState<"hidden" | "in" | "open" | "closing">("open");
  // The note folding into its title pill (collapse) or unfolding out of it (expand)
  const [shellMotion, setShellMotion] = useState<{ kind: "fold" | "folded" | "unfold" } | null>(
    null
  );
  // A docked note lifting off its edge just before it is detached
  const [isLifting, setIsLifting] = useState(false);
  // A free note just docked: still drawn as it was while Windows fades its window out, in
  // case the fade shows the window's live picture (redrawn as a tucked note, which is drawn
  // invisible, only the glass and shadow would be left fading)
  const [fadingAs, setFadingAs] = useState<NoteWindowState | null>(null);
  // A hidden note shown for now: hidden again once the note loses focus
  const [isRevealed, setIsRevealed] = useState(false);
  useEffect(() => {
    const hideAgain = () => setIsRevealed(false);
    window.addEventListener("blur", hideAgain);
    return () => window.removeEventListener("blur", hideAgain);
  }, []);
  // A collapse, expand or detach is playing: further requests wait until it is over
  const motionBusyRef = useRef(false);
  const dockPhaseRef = useRef(dockPhase);
  const playDockInRef = useRef<() => void>(() => {});
  dockPhaseRef.current = dockPhase;
  const overlayOpenRef = useRef(false);
  // A reminder came due: the note is brought to the front once and flashes until touched
  const [isReminderFlash, setIsReminderFlash] = useState(false);
  const attentionKeyRef = useRef<string | null>(null);
  // Dragging the header against an outer screen edge docks the note there on release
  const dockFromDragRef = useRef<(side: DockSide) => void>(() => {});
  const edgeDrag = useEdgeDockDrag((side) => dockFromDragRef.current(side));

  const revealedRef = useRef(false);
  const saveTimerRef = useRef<number | null>(null);
  const opacityTimerRef = useRef<number | null>(null);
  const fontScaleTimerRef = useRef<number | null>(null);
  const fontScaleGenRef = useRef(0);
  const pendingFontScaleRef = useRef<number | null>(null);
  const activeFontScaleRef = useRef<number | null>(null);
  const inFlightFontScalePromiseRef = useRef<Promise<void> | null>(null);
  const fontScaleRef = useRef(1.0);
  const zoomToastTimerRef = useRef<number | null>(null);
  const pendingSaveRef = useRef<PendingSave | null>(null);
  const pendingTabSwitchRef = useRef<string | null>(null);
  const lastSyncedTabRef = useRef<{ tabId: string; content: string } | null>(
    null
  );
  const latestBodyRef = useRef<{
    tabId: string;
    content: string;
    plainText: string;
  } | null>(null);
  const lastLocalEditRef = useRef<number>(0);

  /**
   * Merge an incoming backend NoteRecord without clobbering unsaved local
   * body/title edits, in-flight tab switches, or cursor/undo history on metadata updates.
   */
  const mergeServerNote = useCallback((incoming: NoteRecord) => {
    const pending = pendingSaveRef.current;
    const recentLocalEdit = Date.now() - lastLocalEditRef.current < 800;
    const latestBody = latestBodyRef.current;
    const lockedTabId = pendingTabSwitchRef.current;

    const hasPendingFontScale =
      fontScaleTimerRef.current !== null ||
      pendingFontScaleRef.current !== null ||
      inFlightFontScalePromiseRef.current !== null ||
      activeFontScaleRef.current !== null;

    const effectiveWindow = hasPendingFontScale
      ? {
          ...incoming.window,
          font_scale:
            activeFontScaleRef.current ??
            Number(fontScaleRef.current.toFixed(2)),
        }
      : incoming.window;

    if (
      !hasPendingFontScale &&
      Math.abs(
        incoming.window.font_scale - Number(fontScaleRef.current.toFixed(2))
      ) > 0.001
    ) {
      fontScaleRef.current = incoming.window.font_scale;
    }

    const effectiveActiveTabId =
      lockedTabId && incoming.tabs.some((tab) => tab.id === lockedTabId)
        ? lockedTabId
        : incoming.active_tab_id;

    if (!pending && !recentLocalEdit) {
      const serverActiveTab =
        incoming.tabs.find((tab) => tab.id === effectiveActiveTabId) ??
        incoming.tabs[0];
      const prevSynced = lastSyncedTabRef.current;
      const incomingHydrated = serverActiveTab
        ? hydrateLocalAssets(serverActiveTab.content)
        : "";
      const contentActuallyChanged =
        Boolean(serverActiveTab) &&
        (!prevSynced ||
          prevSynced.tabId !== serverActiveTab.id ||
          prevSynced.content !== incomingHydrated);

      if (serverActiveTab) {
        lastSyncedTabRef.current = {
          tabId: serverActiveTab.id,
          content: incomingHydrated,
        };
        latestBodyRef.current = {
          tabId: serverActiveTab.id,
          content: incomingHydrated,
          plainText: serverActiveTab.plain_text,
        };
      } else {
        lastSyncedTabRef.current = null;
        latestBodyRef.current = null;
      }

      setNote({
        ...incoming,
        active_tab_id: effectiveActiveTabId,
        window: effectiveWindow,
      });
      setTitle(incoming.title);
      if (contentActuallyChanged) {
        setExternalRevision((r) => r + 1);
      }
      return;
    }

    setNote({
      ...incoming,
      active_tab_id: effectiveActiveTabId,
      window: effectiveWindow,
      title: pending ? pending.title : incoming.title,
      tabs: incoming.tabs.map((tab) => {
        if (pending && tab.id === pending.tabId) {
          return {
            ...tab,
            content: pending.content,
            plain_text: pending.plainText,
          };
        }
        if (latestBody && tab.id === latestBody.tabId) {
          return {
            ...tab,
            content: latestBody.content,
            plain_text: latestBody.plainText,
          };
        }
        return tab;
      }),
    });
  }, []);

  const commitPendingFontScale = useCallback((): Promise<void> => {
    const scaleToSave = pendingFontScaleRef.current;
    if (scaleToSave === null) {
      return inFlightFontScalePromiseRef.current ?? Promise.resolve();
    }
    pendingFontScaleRef.current = null;
    const gen = fontScaleGenRef.current;
    let req: Promise<NoteRecord>;
    try {
      req = stashApi.updateStyle(noteIdRef.current, {
        font_scale: scaleToSave,
      });
    } catch (err) {
      req = Promise.reject(err);
    }
    const promise = Promise.resolve(req)
      .then(() => undefined)
      .catch((err) => {
        console.error("Yazı boyutu kaydedilemedi:", err);
      })
      .finally(() => {
        if (inFlightFontScalePromiseRef.current === promise) {
          inFlightFontScalePromiseRef.current = null;
        }
        if (
          fontScaleGenRef.current === gen &&
          fontScaleTimerRef.current === null &&
          pendingFontScaleRef.current === null
        ) {
          activeFontScaleRef.current = null;
        }
      });
    inFlightFontScalePromiseRef.current = promise;
    return promise;
  }, []);

  const flushPendingFontScale = useCallback(async (): Promise<void> => {
    while (
      fontScaleTimerRef.current !== null ||
      pendingFontScaleRef.current !== null ||
      inFlightFontScalePromiseRef.current !== null
    ) {
      if (fontScaleTimerRef.current !== null) {
        window.clearTimeout(fontScaleTimerRef.current);
        fontScaleTimerRef.current = null;
      }
      if (pendingFontScaleRef.current !== null) {
        await commitPendingFontScale();
      } else if (inFlightFontScalePromiseRef.current !== null) {
        await inFlightFontScalePromiseRef.current;
      }
    }
  }, [commitPendingFontScale]);

  const flushPendingSave = useCallback(async () => {
    const fontScaleFlush = flushPendingFontScale();
    if (saveTimerRef.current) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    const payload = pendingSaveRef.current;
    if (!payload) {
      await fontScaleFlush;
      return;
    }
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
    } finally {
      await fontScaleFlush;
    }
  }, [flushPendingFontScale]);

  // Load initial note & subscribe to backend updates
  useEffect(() => {
    let active = true;
    const id = noteIdRef.current;

    stashApi
      .getNote(id)
      .then((loaded) => {
        if (!active) return;
        noteIdRef.current = loaded.id;
        fontScaleRef.current = loaded.window.font_scale;
        const firstActive =
          loaded.tabs.find((tab) => tab.id === loaded.active_tab_id) ??
          loaded.tabs[0];
        if (firstActive) {
          lastSyncedTabRef.current = {
            tabId: firstActive.id,
            content: hydrateLocalAssets(firstActive.content),
          };
        }
        setLoadError(null);
        setNote(loaded);
        setTitle(loaded.title);
      })
      .catch((err) => {
        console.error("Not yüklenemedi:", err);
        if (!active) return;
        // Backend errors are English developer text: keep them as a detail line only
        setLoadError(err instanceof Error ? err.message : String(err));
        void stashApi.revealCurrentWindow();
      });

    let unlisten: (() => void) | undefined;
    stashApi
      .onNoteUpdated((updated) => {
        if (updated.id !== noteIdRef.current) return;
        mergeServerNote(updated);
      })
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      });

    const handleBeforeUnload = () => {
      void flushPendingSave();
    };
    window.addEventListener("beforeunload", handleBeforeUnload);

    // Hidden windows are freed shortly after "hide all" / tucking: save first
    let unlistenFlush: (() => void) | undefined;
    void stashApi
      .onFlushRequest(() => void flushPendingSave())
      .then((fn) => {
        if (!active) fn();
        else unlistenFlush = fn;
      });

    return () => {
      active = false;
      unlisten?.();
      unlistenFlush?.();
      window.removeEventListener("beforeunload", handleBeforeUnload);
      void flushPendingSave();
      if (opacityTimerRef.current) window.clearTimeout(opacityTimerRef.current);
      if (zoomToastTimerRef.current) {
        window.clearTimeout(zoomToastTimerRef.current);
      }
    };
  }, [flushPendingSave, mergeServerNote]);

  // Reveal the native window only after React commits the styled note surface (double-rAF, zero white flash)
  useEffect(() => {
    if (!note || revealedRef.current) return;
    revealedRef.current = true;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        // A docked note opened beside its edge slides out once its window is showing (one
        // tucked away meanwhile stays hidden, drawn tucked, until it is opened again)
        void stashApi
          .revealCurrentWindow()
          .then((shown) => {
            if (shown !== false) playDockInRef.current();
          })
          .catch(() => {});
      });
    });
  }, [note]);

  // Load lightweight tag suggestions on-demand only when the user opens tag input
  useEffect(() => {
    if (!isAddingTag) return;
    let active = true;
    stashApi
      .listTags()
      .then((tags) => {
        if (active) setAllKnownTags(tags);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [isAddingTag]);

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
      const rawClamped = Math.min(1.75, Math.max(0.75, nextScale));
      fontScaleRef.current = rawClamped;
      const clamped = +rawClamped.toFixed(2);
      setNote((prev) =>
        prev && prev.window.font_scale !== clamped
          ? { ...prev, window: { ...prev.window, font_scale: clamped } }
          : prev
      );
      showZoomFeedback(clamped);
      fontScaleGenRef.current += 1;
      pendingFontScaleRef.current = clamped;
      activeFontScaleRef.current = clamped;
      if (fontScaleTimerRef.current !== null) {
        window.clearTimeout(fontScaleTimerRef.current);
      }
      fontScaleTimerRef.current = window.setTimeout(() => {
        fontScaleTimerRef.current = null;
        void commitPendingFontScale();
      }, 120);
    },
    [commitPendingFontScale, showZoomFeedback]
  );

  // Non-passive wheel listener for smooth Ctrl/Cmd+Scroll & trackpad pinch zoom without WebView zoom
  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      if (e.deltaY === 0) return;
      const mac = isMacOS();
      if (!e.ctrlKey && !(mac && e.metaKey)) return;
      e.preventDefault();
      // macOS trackpad pinch-to-zoom sends wheel events with ctrlKey=true and small deltaY values;
      // macOS trackpad Cmd+Scroll also sends pixel-mode events with small deltaY values.
      const isSmoothTrackpad =
        mac &&
        ((e.ctrlKey && !e.metaKey) ||
          (e.metaKey && e.deltaMode === 0 && Math.abs(e.deltaY) < 40));
      const delta = isSmoothTrackpad
        ? Math.max(-0.06, Math.min(0.06, -e.deltaY * 0.005))
        : e.deltaY < 0
          ? 0.08
          : -0.08;
      if (delta === 0) return;
      handleFontScaleChange(fontScaleRef.current + delta);
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, [handleFontScaleChange]);

  // Keyboard shortcuts inside note window (stable ref avoids re-binding per keystroke)
  const noteRef = useRef<NoteRecord | null>(null);
  noteRef.current = note;

  const dockSide = note?.window.dock_side ?? null;
  const prevDockSideRef = useRef(dockSide);
  // Just detached from an edge: the backend hid the window while it changed shape and gave
  // it its glass and shadow. It is shown, as it is, once this new shape has painted (no
  // white frame); Windows fades it in, glass, shadow and note together. (Any CSS motion of
  // the note inside its window would leave the shadow behind as an empty outline.)
  useEffect(() => {
    setDockPhase(dockSide ? "hidden" : "open");
    setIsLifting(false);
    const from = prevDockSideRef.current;
    prevDockSideRef.current = dockSide;
    if (from === null || dockSide !== null) return;
    // A hidden window may get no animation frames at all: a short timer stands in, and
    // whichever comes first shows the window
    let revealed = false;
    const reveal = () => {
      if (revealed) return;
      revealed = true;
      void stashApi.revealCurrentWindow();
    };
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(reveal);
    });
    const timer = window.setTimeout(reveal, 60);
    return () => {
      revealed = true;
      cancelAnimationFrame(frame);
      window.clearTimeout(timer);
    };
  }, [dockSide]);

  // Slide out of the tab only once the window is really on screen (an animation started
  // while the window is hidden would be over before anyone sees it)
  const playDockIn = useCallback(() => {
    if (!noteRef.current?.window.dock_side) return;
    setDockPhase((phase) => (phase === "hidden" ? "in" : phase));
  }, []);
  // "in" ends when the slide really finishes (a window that was just shown may start
  // drawing a little late; cutting the slide short on a fixed timer made the note pop in).
  // The long timer only covers reduced motion, where no animation runs at all.
  useEffect(() => {
    if (dockPhase !== "in") return;
    const timer = window.setTimeout(
      () => setDockPhase((phase) => (phase === "in" ? "open" : phase)),
      1500
    );
    return () => window.clearTimeout(timer);
  }, [dockPhase]);
  // Start the slide on the next frame, with a timer in case the freshly shown window is
  // slow to produce one (playDockIn only acts once)
  const playDockInSoon = useCallback(() => {
    requestAnimationFrame(playDockIn);
    window.setTimeout(playDockIn, 80);
  }, [playDockIn]);
  playDockInRef.current = playDockInSoon;
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];
    const keep = (fn: () => void) => {
      if (!active) fn();
      else unlisteners.push(fn);
    };
    void stashApi.onDockShown(playDockInSoon).then(keep);
    // Backstop: a docked window that gets the focus is on screen
    const onFocus = () => {
      if (dockPhaseRef.current === "hidden") playDockIn();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      active = false;
      unlisteners.forEach((fn) => fn());
      window.removeEventListener("focus", onFocus);
    };
  }, [playDockIn, playDockInSoon]);

  const tuckToEdge = useCallback(() => {
    const current = noteRef.current;
    if (!current?.window.dock_side) return;
    if (dockPhaseRef.current !== "open" && dockPhaseRef.current !== "in") return;
    setIsPaletteOpen(false);
    setIsSearchOpen(false);
    setIsAppearanceOpen(false);
    setIsReminderOpen(false);
    setIsAddingTag(false);
    const reduceMotion = prefersReducedMotion();
    setDockPhase("closing");
    window.setTimeout(
      () => {
        // The backend hides this window and frees it shortly after; if the note is opened
        // again before that, the same window is shown and slides out again
        void flushPendingSave()
          .then(() => stashApi.setDockOpen(current.id, false))
          // Stays drawn invisible while hidden, ready to slide out again when reopened
          .then(() => setDockPhase("hidden"))
          .catch(() => setDockPhase("open"));
      },
      reduceMotion ? 0 : 170
    );
  }, [flushPendingSave]);

  const bringReminderToAttention = useCallback(async () => {
    const current = noteRef.current;
    if (!current) return;
    // One alert per reminder time, even if both the event and the on-load check fire
    const key = current.reminder_at ?? "due";
    if (attentionKeyRef.current === key) return;
    attentionKeyRef.current = key;

    try {
      // A docked note is already open beside its edge: the backend opened it for the reminder
      if (!current.window.dock_side && current.window.is_collapsed) {
        await flushPendingSave();
        mergeServerNote(await stashApi.setCollapsed(current.id, false));
        // The pill had no glass; the expanded note gets it back
        void stashApi.setWindowGlass(true).catch(() => {});
      }
      await stashApi.raiseCurrentWindowForAttention();
    } catch {
      // still flash below even if the window could not be raised
    }
    setIsReminderFlash(true);
  }, [flushPendingSave, mergeServerNote]);

  const bringReminderRef = useRef(bringReminderToAttention);
  bringReminderRef.current = bringReminderToAttention;

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let active = true;
    void stashApi
      .onReminderDue(() => void bringReminderRef.current())
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  // A window opened by the reminder itself can miss the event: check once after loading
  const loadedNoteId = note?.id ?? null;
  useEffect(() => {
    const current = noteRef.current;
    if (!loadedNoteId || !current?.reminder_at || !current.reminder_notified) return;
    const sinceDue = Date.now() - Date.parse(current.reminder_at);
    if (sinceDue >= 0 && sinceDue < 2 * 60 * 1000) {
      void bringReminderRef.current();
    }
  }, [loadedNoteId]);

  // The first click or key press in the note ends the flash
  useEffect(() => {
    if (!isReminderFlash) return;
    const release = () => setIsReminderFlash(false);
    window.addEventListener("pointerdown", release, { once: true });
    window.addEventListener("keydown", release, { once: true });
    return () => {
      window.removeEventListener("pointerdown", release);
      window.removeEventListener("keydown", release);
    };
  }, [isReminderFlash]);

  const undockFromEdge = useCallback(async () => {
    const current = noteRef.current;
    if (!current?.window.dock_side || motionBusyRef.current) return;
    motionBusyRef.current = true;
    setIsPaletteOpen(false);
    setIsSearchOpen(false);
    setIsAppearanceOpen(false);
    setIsReminderOpen(false);
    await flushPendingSave();
    // It lifts off its edge, then the backend hides it while it turns into a free note
    if (!prefersReducedMotion()) {
      setIsLifting(true);
      await new Promise((resolve) => window.setTimeout(resolve, LIFT_MS));
    }
    try {
      mergeServerNote(await stashApi.setDocked(current.id, null));
    } catch {
      setIsLifting(false);
    } finally {
      motionBusyRef.current = false;
    }
  }, [flushPendingSave, mergeServerNote]);

  // Collapse folds the note into its title pill before the window shrinks; expand grows the
  // window first and unfolds the note out of the pill. The glass is off meanwhile: it fills
  // the whole window, so it would show as a grey box around the folding note.
  const setCollapsedAnimated = useCallback(
    async (collapsed: boolean) => {
      const current = noteRef.current;
      if (
        !current ||
        current.window.dock_side ||
        current.window.is_collapsed === collapsed ||
        motionBusyRef.current
      ) {
        return;
      }
      motionBusyRef.current = true;
      const done = () => {
        motionBusyRef.current = false;
      };
      setIsPaletteOpen(false);
      setIsSearchOpen(false);
      setIsAppearanceOpen(false);
      setIsReminderOpen(false);
      setIsAddingTag(false);
      try {
        await flushPendingSave();
        if (prefersReducedMotion()) {
          mergeServerNote(await stashApi.setCollapsed(current.id, collapsed));
          // The backend drops a pill's glass; an expanded note gets it back
          if (!collapsed) void stashApi.setWindowGlass(true).catch(() => {});
          return done();
        }
      } catch {
        return done();
      }
      // Only the glass goes: the shadow stays, as turning it off and on jolts the window
      await stashApi.setWindowGlass(false, { keepShadow: true }).catch(() => {});
      const restoreGlass = () => void stashApi.setWindowGlass(true).catch(() => {});
      if (collapsed) {
        // The pill fades in over the folding note, so the real one looks the same
        setShellMotion({ kind: "fold" });
        await new Promise((resolve) => window.setTimeout(resolve, FOLD_MS));
        // Held folded until the window is pill-sized: before that the pill's layout would
        // fill the whole window for a frame
        setShellMotion({ kind: "folded" });
        try {
          mergeServerNote(await stashApi.setCollapsed(current.id, true));
          await waitForWindowSize(true);
        } catch {
          // Stays expanded
        }
        setShellMotion(null);
        restoreGlass();
        return done();
      }
      // Held folded (only the pill shows) while the window grows and the full note paints
      setShellMotion({ kind: "folded" });
      try {
        mergeServerNote(await stashApi.setCollapsed(current.id, false));
      } catch {
        setShellMotion(null);
        restoreGlass();
        return done();
      }
      const start = () =>
        setShellMotion((m) => (m?.kind === "folded" ? { kind: "unfold" } : m));
      await waitForWindowSize(false);
      requestAnimationFrame(() => requestAnimationFrame(start));
      window.setTimeout(start, 60);
      window.setTimeout(() => {
        setShellMotion((m) => (m?.kind === "unfold" || m?.kind === "folded" ? null : m));
        restoreGlass();
        done();
      }, UNFOLD_MS + 100);
    },
    [flushPendingSave, mergeServerNote]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const current = noteRef.current;
      if (!current) return;
      const primary = isPrimaryModifier(e);
      const k = e.key.toLowerCase();
      if (primary && !e.shiftKey && !e.altKey && k === "k") {
        e.preventDefault();
        if (!current.window.is_collapsed) {
          setIsPaletteOpen((o) => !o);
        }
      } else if (primary && !e.shiftKey && !e.altKey && k === "f") {
        e.preventDefault();
        if (!current.window.is_collapsed) {
          // Searching a hidden note shows it; closing the search leaves it as it is
          if (!isSearchOpenRef.current) setIsRevealed(true);
          setIsSearchOpen((o) => !o);
        }
      } else if (primary && !e.shiftKey && !e.altKey && k === "n") {
        e.preventDefault();
        void stashApi.createNote();
      } else if (primary && !e.shiftKey && !e.altKey && k === "l") {
        e.preventDefault();
        void stashApi
          .setLocked(current.id, !current.window.is_locked)
          .then(mergeServerNote);
      } else if (
        primary &&
        !e.altKey &&
        k === "m" &&
        (isMacOS() ? e.shiftKey : !e.shiftKey)
      ) {
        e.preventDefault();
        if (current.window.dock_side) {
          tuckToEdge();
          return;
        }
        void setCollapsedAnimated(!current.window.is_collapsed);
      } else if (primary && !e.shiftKey && !e.altKey && e.key === "0") {
        e.preventDefault();
        handleFontScaleChange(1.0);
      } else if (primary && !e.altKey && (e.key === "+" || e.key === "=")) {
        e.preventDefault();
        handleFontScaleChange(fontScaleRef.current + 0.1);
      } else if (primary && !e.altKey && e.key === "-") {
        e.preventDefault();
        handleFontScaleChange(fontScaleRef.current - 0.1);
      } else if (
        e.key === "Escape" &&
        current.window.dock_side &&
        (dockPhaseRef.current === "open" || dockPhaseRef.current === "in") &&
        !overlayOpenRef.current
      ) {
        // Esc first closes whatever overlay is open; with none open it tucks the note away
        e.preventDefault();
        tuckToEdge();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleFontScaleChange, mergeServerNote, setCollapsedAnimated, tuckToEdge]);

  if (loadError) {
    return (
      <div className="flex h-full w-full flex-col overflow-hidden rounded-lg border border-white/10 bg-[#1B1D24]/95 text-[#F3F4F6]">
        <div
          onMouseDown={(e) => {
            if (isSecondaryClick(e) || (e.target as HTMLElement).closest("button")) {
              return;
            }
            void stashApi.startWindowDragging();
          }}
          className="flex h-9 shrink-0 items-center justify-between border-b border-white/10 px-3 text-xs select-none"
        >
          <span className="font-semibold">Stash</span>
          <button
            type="button"
            onClick={() => void stashApi.closeCurrentWindow()}
            className="cursor-pointer rounded px-2 py-0.5 text-white/70 hover:bg-white/10 hover:text-white"
          >
            ✕
          </button>
        </div>
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-5 text-center">
          <p className="text-xs text-white/75">
            {locale === "en" ? "Could not load this note." : "Not yüklenemedi."}
          </p>
          <p className="max-w-full break-words text-[10px] text-white/45">{loadError}</p>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="cursor-pointer rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-medium text-white hover:opacity-90"
            >
              {locale === "en" ? "Reload" : "Yeniden Dene"}
            </button>
            <button
              type="button"
              onClick={() => void stashApi.closeCurrentWindow()}
              className="cursor-pointer rounded-lg border border-white/15 px-3 py-1.5 text-xs font-medium text-white/80 hover:bg-white/10"
            >
              {t.close}
            </button>
          </div>
        </div>
      </div>
    );
  }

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
  } = fadingAs ?? note.window;
  const keep_open = note.window.keep_open ?? false;
  const is_obscured = note.window.is_obscured ?? false;
  const isContentHidden = is_obscured && !isRevealed;
  const toggleObscured = () => {
    const next = !is_obscured;
    setIsRevealed(false);
    setNote((p) => (p ? { ...p, window: { ...p.window, is_obscured: next } } : p));
    stashApi
      .setObscured(note.id, next)
      .then(mergeServerNote)
      .catch(() => {
        setNote((p) => (p ? { ...p, window: { ...p.window, is_obscured: !next } } : p));
      });
  };

  // Edge-Docked Side Note Mode
  overlayOpenRef.current =
    isSearchOpen || isPaletteOpen || isAppearanceOpen || isReminderOpen || isAddingTag;

  // Free notes animate the note itself; a docked note animates its whole frame (header
  // chips and note together)
  const shellAnimationClass = dock_side || !shellMotion ? "" : `note-${shellMotion.kind}`;
  const frameAnimationClass = !dock_side
    ? ""
    : isLifting
      ? `dock-lift-${dock_side}`
      : dockPhase === "hidden"
      ? "dock-pre"
      : dockPhase === "in"
        ? `dock-in-${dock_side}`
        : dockPhase === "closing"
          ? `dock-out-${dock_side}`
          : "";
  const edgeShape =
    dock_side === "left" ? "rounded-r-xl" : dock_side === "right" ? "rounded-l-xl" : "rounded-lg";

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
    // Already on that edge: just tuck it back into its tab
    if (note.window.dock_side === side) {
      tuckToEdge();
      return;
    }
    setIsPaletteOpen(false);
    setIsSearchOpen(false);
    await flushPendingSave();
    // The note becomes a tab on the edge rail; the backend hides this window as it is and
    // Windows fades it out, glass, shadow and rounded corners together. (Turning the glass
    // or shadow off first, or moving the note inside its window, left a grey box or pale
    // corner dots behind while it faded.)
    const wasFree = !note.window.dock_side;
    if (wasFree) setFadingAs(note.window);
    try {
      setNote(await stashApi.setDocked(note.id, side));
      if (wasFree) window.setTimeout(() => setFadingAs(null), DOCK_FADE_MS);
    } catch {
      // Stays a free note
      setFadingAs(null);
    }
  };

  dockFromDragRef.current = (side) => void handleDock(side);

  const handleCloseNote = async () => {
    await flushPendingSave();
    await stashApi.closeNote(note.id);
  };

  const handleSelectTab = async (tabId: string) => {
    if (tabId === activeTab.id) return;
    pendingTabSwitchRef.current = tabId;
    try {
      await flushPendingSave();
      latestBodyRef.current = null;
      const updated = await stashApi.setActiveTab(note.id, tabId);
      const nextTab = updated.tabs.find((tab) => tab.id === updated.active_tab_id);
      if (nextTab) {
        lastSyncedTabRef.current = {
          tabId: nextTab.id,
          content: hydrateLocalAssets(nextTab.content),
        };
      }
      setNote(updated);
    } finally {
      if (pendingTabSwitchRef.current === tabId) {
        pendingTabSwitchRef.current = null;
      }
    }
  };

  const handleAddTab = async () => {
    await flushPendingSave();
    latestBodyRef.current = null;
    const updated = await stashApi.addNoteTab(note.id);
    pendingTabSwitchRef.current = updated.active_tab_id;
    const nextTab = updated.tabs.find((tab) => tab.id === updated.active_tab_id);
    if (nextTab) {
      lastSyncedTabRef.current = {
        tabId: nextTab.id,
        content: hydrateLocalAssets(nextTab.content),
      };
    }
    setNote(updated);
    window.setTimeout(() => {
      if (pendingTabSwitchRef.current === updated.active_tab_id) {
        pendingTabSwitchRef.current = null;
      }
    }, 350);
  };

  const handleRenameTab = (tabId: string, newTitle: string) => {
    void stashApi.renameNoteTab(note.id, tabId, newTitle).then(mergeServerNote);
  };

  const handleDeleteTab = async (tabId: string) => {
    await flushPendingSave();
    latestBodyRef.current = null;
    const updated = await stashApi.deleteNoteTab(note.id, tabId);
    const nextTab = updated.tabs.find((tab) => tab.id === updated.active_tab_id);
    if (nextTab) {
      lastSyncedTabRef.current = {
        tabId: nextTab.id,
        content: hydrateLocalAssets(nextTab.content),
      };
    }
    setNote(updated);
  };

  const hasActiveReminder = Boolean(note.reminder_at && !note.reminder_notified);
  const hydratedTabContent = hydrateLocalAssets(activeTab.content);
  const checklistProgress = countChecklistProgress(hydratedTabContent);

  const paletteActions: PaletteCustomAction[] = [
    {
      id: "in-note-search",
      label: t.actInNoteSearch,
      hint: primaryShortcut("F"),
      keywords: "bul search ara find ctrl+f cmd+f ⌘f",
      run: () => {
        if (is_collapsed) return;
        setIsSearchOpen(true);
        setIsRevealed(true);
      },
    },
    {
      id: "toggle-obscure",
      label: is_obscured ? t.unobscureNote : t.obscureNote,
      keywords: "gizle göster hide show blur privacy",
      run: toggleObscured,
    },
    {
      id: "toggle-lock",
      label: is_locked ? t.actUnlockNote : t.actLockNote,
      hint: primaryShortcut("L"),
      keywords: "kilit lock ctrl+l cmd+l ⌘l",
      run: () =>
        void stashApi.setLocked(note.id, !is_locked).then(mergeServerNote),
    },
    {
      id: "toggle-pin",
      label: is_pinned ? t.actUnpinNote : t.actPinNote,
      keywords: "pin sabitle",
      run: () =>
        void stashApi.setPinned(note.id, !is_pinned).then(mergeServerNote),
    },
    {
      id: "dock-right",
      label: t.actDockRight,
      keywords: "dock kenar",
      run: () => void handleDock("right"),
    },
    ...((note.tags?.length ?? 0) < 10
      ? [
          {
            id: "add-tag",
            label: t.actAddTag,
            keywords: "tag etiket #",
            run: () => {
              if (!is_locked && !is_collapsed) setIsAddingTag(true);
            },
          },
        ]
      : []),
  ];

  const shell = (
    <div
      data-testid="note-shell"
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      className={`relative flex h-full w-full flex-col overflow-hidden ${edgeShape} transition-colors duration-150 ${shellAnimationClass} ${isReminderFlash ? "reminder-flash" : ""}`}
      style={{
        backgroundColor: `rgba(${theme.surfaceRgb}, ${opacity})`,
        color: theme.text,
        border: `1px solid ${theme.border}`,
        // Flush with the screen edge on that side (the top edge has the header chips)
        ...(dock_side === "right" && { borderRight: "none" }),
        ...(dock_side === "left" && { borderLeft: "none" }),
        ["--flash-color" as string]: theme.accent,
        boxShadow: theme.isDark
          ? "inset 0 1px 0 rgba(255, 255, 255, 0.08)"
          : "inset 0 1px 0 rgba(255, 255, 255, 0.72)",
      }}
    >
      {/* Drag-to-edge preview: an accent bar on the edge the note will dock to on release */}
      {edgeDrag.edgeHint && (
        <div
          data-testid="edge-dock-hint"
          className={`pointer-events-none absolute inset-0 z-50 flex ${
            edgeDrag.edgeHint === "top" ? "flex-col" : "items-center"
          }`}
          style={{
            justifyContent: edgeDrag.edgeHint === "right" ? "flex-end" : "flex-start",
            backgroundColor: `rgba(${theme.surfaceRgb}, 0.35)`,
          }}
        >
          <div
            className={edgeDrag.edgeHint === "top" ? "h-1.5 w-full" : "h-full w-1.5"}
            style={{
              backgroundColor: theme.accent,
              boxShadow: `0 0 14px 2px ${theme.accent}`,
            }}
          />
          <span
            className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 rounded-md px-2 py-1 text-[11px] font-semibold"
            style={{ backgroundColor: theme.popoverBg, color: theme.text }}
          >
            {t.dockDropHint(edgeDrag.edgeHint)}
          </span>
        </div>
      )}
      {/* Resizing from the note's own borders and corners (not while it is a pill or moving) */}
      {!is_collapsed && !shellMotion && !isLifting && (
        <ResizeHandles dockSide={dock_side} color={theme.muted} isHovered={isHovered} />
      )}
      {!dock_side && <NoteTitlebar
        theme={theme}
        locale={locale}
        title={title}
        isHovered={isHovered}
        isPinned={is_pinned}
        isLocked={is_locked}
        isObscured={is_obscured}
        onToggleObscured={toggleObscured}
        isKeepOpen={keep_open}
        dragHandlers={edgeDrag}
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
        onToggleKeepOpen={() => {
          const next = !keep_open;
          setNote((p) =>
            p ? { ...p, window: { ...p.window, keep_open: next } } : p
          );
          void stashApi.setKeepOpen(note.id, next).then(mergeServerNote);
        }}
        onToggleLock={() => {
          const next = !is_locked;
          setNote((p) =>
            p ? { ...p, window: { ...p.window, is_locked: next } } : p
          );
          void stashApi.setLocked(note.id, next).then(mergeServerNote);
        }}
        onToggleCollapse={() => void setCollapsedAnimated(!is_collapsed)}
        onToggleReminder={() => {
          setIsAppearanceOpen(false);
          setIsReminderOpen((o) => !o);
        }}
        onToggleAppearance={() => {
          setIsReminderOpen(false);
          setIsAppearanceOpen((o) => !o);
        }}
        onClose={() => void handleCloseNote()}
      />}

      {isReminderOpen && !is_collapsed && (
        <ReminderPopover
          theme={theme}
          locale={locale}
          reminderAt={note.reminder_at}
          docked={dock_side !== null}
          onSetReminder={(iso) => {
            void stashApi.setReminder(note.id, iso).then(mergeServerNote);
          }}
          onClose={() => setIsReminderOpen(false)}
        />
      )}

      {isAppearanceOpen && !is_collapsed && (
        <AppearancePopover
          theme={theme}
          locale={locale}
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

      {/* Multi-Page Note Tabs (only visible when note has 2 or more tabs) */}
      {!is_collapsed && (
        <NoteTabsBar
          theme={theme}
          locale={locale}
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
            placeholder={t.titlePlaceholder}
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

          <div className="relative flex min-h-0 flex-1 flex-col">
          <div
            data-testid="note-content"
            className="flex min-h-0 flex-1 flex-col transition-[filter] duration-200"
            inert={isContentHidden}
            aria-hidden={isContentHidden || undefined}
            style={
              isContentHidden
                ? { filter: "blur(8px) saturate(0.85)", userSelect: "none", pointerEvents: "none" }
                : undefined
            }
          >
          <NoteEditor
            tabId={activeTab.id}
            locale={locale}
            externalRevision={externalRevision}
            noteTitle={title}
            initialContent={hydratedTabContent}
            theme={theme}
            fontScale={font_scale}
            isLocked={is_locked}
            showFormatBar={isHovered}
            isTitleFocused={isTitleFocused}
            titleColor={note.title_color ?? null}
            hasTags={(note.tags?.length ?? 0) > 0}
            completedTasksCount={checklistProgress.done}
            isSearchOpen={isSearchOpen}
            onCloseSearch={() => setIsSearchOpen(false)}
            onChangeTitleColor={handleChangeTitleColor}
            onToggleAddTag={
              (note.tags?.length ?? 0) < 10
                ? () => setIsAddingTag((a) => !a)
                : undefined
            }
            onTrashNote={() => {
              void flushPendingSave().then(() => stashApi.moveToTrash(note.id));
            }}
            onChange={(html, plainText) => {
              lastSyncedTabRef.current = {
                tabId: activeTab.id,
                content: html,
              };
              latestBodyRef.current = {
                tabId: activeTab.id,
                content: html,
                plainText,
              };
              setNote((prev) =>
                prev
                  ? {
                      ...prev,
                      tabs: prev.tabs.map((tab) =>
                        tab.id === activeTab.id
                          ? { ...tab, content: html, plain_text: plainText }
                          : tab
                      ),
                    }
                  : prev
              );
              scheduleSave(title, html, plainText, activeTab.id);
            }}
          />
          </div>

          {isContentHidden && (
            <ObscuredCover theme={theme} locale={locale} onReveal={() => setIsRevealed(true)} />
          )}
          </div>

          <NoteTagsBar
            theme={theme}
            locale={locale}
            tags={note.tags ?? []}
            suggestions={allKnownTags}
            isLocked={is_locked}
            isAdding={isAddingTag}
            onStopAdding={() => setIsAddingTag(false)}
            onUpdateTags={handleUpdateTags}
          />

          {/* Quiet status strip: active reminder, lock badge, or zoom toast */}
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
                    {t.readOnly}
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
                    {formatReminderLabel(note.reminder_at, locale, t.today)}
                    <button
                      type="button"
                      title={t.removeReminderTooltip}
                      onClick={() =>
                        void stashApi
                          .setReminder(note.id, null)
                          .then(mergeServerNote)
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

      <CommandPalette
        open={isPaletteOpen}
        theme={theme}
        locale={locale}
        onChangeLocale={setLocale}
        currentNoteId={note.id}
        extraActions={paletteActions}
        onClose={() => setIsPaletteOpen(false)}
      />
      {/* The pill drawn over the folding note, exactly where and how the real pill will be.
          Last child, so the note's title bar stays the shell's first child: the one it
          cross-fades with */}
      {!dock_side && shellMotion && (shellMotion.kind === "fold" || shellMotion.kind === "folded" || shellMotion.kind === "unfold") && (
        <div
          aria-hidden
          inert
          data-testid="pill-replica"
          className="pill-replica"
          style={{
            // No background of its own: the note's shows through, as under the real pill
            borderRight: `1px solid ${theme.border}`,
            borderBottom: `1px solid ${theme.border}`,
          }}
        >
          <NoteTitlebar
            decorative
            theme={theme}
            locale={locale}
            title={title}
            isHovered={false}
            isPinned={is_pinned}
            isLocked={is_locked}
            isKeepOpen={keep_open}
            isCollapsed
            hasReminder={hasActiveReminder}
            isReminderOpen={false}
            isAppearanceOpen={false}
            onNewNote={() => {}}
            onOpenHub={() => {}}
            onTogglePin={() => {}}
            onToggleLock={() => {}}
            onToggleKeepOpen={() => {}}
            onToggleCollapse={() => {}}
            onToggleReminder={() => {}}
            onToggleAppearance={() => {}}
            onClose={() => {}}
          />
        </div>
      )}
    </div>
  );

  const dockedHeader = dock_side && (
    <DockedNoteHeader
      theme={theme}
      locale={locale}
      title={title}
      side={dock_side}
      isLocked={is_locked}
      isObscured={is_obscured}
      onToggleObscured={toggleObscured}
      isKeepOpen={keep_open}
      hasReminder={hasActiveReminder}
      isReminderOpen={isReminderOpen}
      isAppearanceOpen={isAppearanceOpen}
      onTuck={tuckToEdge}
      onUndock={() => void undockFromEdge()}
      onNewNote={() => void stashApi.createNote()}
      onToggleLock={() => {
        const next = !is_locked;
        setNote((p) => (p ? { ...p, window: { ...p.window, is_locked: next } } : p));
        void stashApi.setLocked(note.id, next).then(mergeServerNote);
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
  );
  // Opened out of its edge tab: header chips over the note, which sits flush with the edge.
  // A free note uses the same frame without the chips, so docking or detaching keeps the
  // note (and its editor's undo history and caret) mounted.
  return (
    <div
      data-testid={dock_side ? "dock-frame" : undefined}
      onAnimationEnd={(e) => {
        if (e.target !== e.currentTarget) return;
        setDockPhase((phase) => (phase === "in" ? "open" : phase));
      }}
      className={`flex h-full w-full flex-col ${frameAnimationClass}`}
      style={dock_side ? { color: theme.text } : undefined}
    >
      {dockedHeader}
      <div className="min-h-0 flex-1">{shell}</div>
    </div>
  );
}
