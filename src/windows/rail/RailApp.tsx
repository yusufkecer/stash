import { useEffect, useRef, useState } from "react";

import { useAppLocale } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import type { DockSide, RailSnapshot } from "@/lib/types";
import { SideNoteTab } from "@/windows/note/SideNoteTab";

/** Length of a tab along its edge and the free space kept at the screen corners
 *  (match DOCK_HEIGHT / DOCK_EDGE_MARGIN in the backend). */
export const RAIL_TAB_LENGTH = 132;
export const RAIL_EDGE_MARGIN = 48;

function sideFromUrl(): DockSide {
  const side = new URLSearchParams(window.location.search).get("side");
  return side === "left" || side === "top" ? side : "right";
}

/**
 * One transparent strip along a screen edge that draws every tucked note tab on that edge.
 * Tucked notes have no windows of their own: clicking a tab opens the note beside the edge.
 */
export function RailApp() {
  const { locale, t } = useAppLocale();
  const [snapshot, setSnapshot] = useState<RailSnapshot | null>(null);
  const [drag, setDrag] = useState<{ id: string; start: number; offset: number } | null>(null);
  const dragRef = useRef(drag);
  dragRef.current = drag;

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void stashApi
      .onRailUpdated((next) => {
        if (active) setSnapshot(next);
      })
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      });
    void stashApi
      .getRailTabs()
      .then((initial) => {
        // A rail:updated that arrived first is newer than this answer
        if (active && initial) setSnapshot((current) => current ?? initial);
      })
      .catch(() => {});
    // The rail window starts hidden: show it only once this transparent page has painted,
    // so a fresh (white) WebView never flashes down the screen edge
    // (a hidden window may get no animation frames: a short timer stands in)
    let revealed = false;
    const reveal = () => {
      if (revealed) return;
      revealed = true;
      void stashApi.revealCurrentWindow();
    };
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(reveal);
    });
    const revealTimer = window.setTimeout(reveal, 60);
    return () => {
      active = false;
      unlisten?.();
      cancelAnimationFrame(frame);
      window.clearTimeout(revealTimer);
    };
  }, []);

  // The dragged tab was removed (note closed or archived elsewhere): end the drag
  useEffect(() => {
    if (drag && !snapshot?.tabs.some((tab) => tab.id === drag.id)) {
      setDrag(null);
      void stashApi.setRailInteracting(false).catch(() => {});
    }
  }, [drag, snapshot]);

  const side = snapshot?.side ?? sideFromUrl();
  const isTop = side === "top";
  const clampOffset = (offset: number) => {
    const edgeLength = isTop ? window.innerWidth : window.innerHeight;
    const max = Math.max(RAIL_EDGE_MARGIN, edgeLength - RAIL_TAB_LENGTH - RAIL_EDGE_MARGIN);
    return Math.min(max, Math.max(RAIL_EDGE_MARGIN, offset));
  };

  const finishDrag = () => {
    const current = dragRef.current;
    if (!current) return;
    setDrag(null);
    if (current.offset !== current.start) {
      // Keep the tab where it was dropped until the backend's update comes back
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              tabs: prev.tabs.map((tab) =>
                tab.id === current.id ? { ...tab, offset: current.offset } : tab
              ),
            }
          : prev
      );
      void stashApi.moveRailTab(current.id, current.offset).catch(() => {});
    }
    void stashApi.setRailInteracting(false).catch(() => {});
  };

  const openNote = (id: string) => void stashApi.setDockOpen(id, true).catch(() => {});
  const detachNote = (id: string) => void stashApi.setDocked(id, null).catch(() => {});

  return (
    <div className="relative h-screen w-screen select-none overflow-hidden">
      {snapshot?.tabs.map((tab) => {
        const offset = drag?.id === tab.id ? drag.offset : tab.offset;
        return (
          <div
            key={tab.id}
            data-testid={`rail-tab-${tab.id}`}
            className="absolute"
            style={
              isTop
                ? { left: offset, top: 0, width: RAIL_TAB_LENGTH, height: "100%" }
                : { top: offset, left: 0, height: RAIL_TAB_LENGTH, width: "100%" }
            }
          >
            <SideNoteTab
              theme={getTheme(tab.color)}
              locale={locale}
              title={tab.title}
              side={side}
              hasReminder={tab.has_reminder}
              onOpen={() => openNote(tab.id)}
              onMenu={() =>
                void stashApi
                  .showContextMenu([
                    { text: t.dockOpenNote, action: () => openNote(tab.id) },
                    { text: t.dockDetach, action: () => detachNote(tab.id) },
                  ])
                  .catch(() => {})
              }
              onDragStart={() => {
                setDrag({ id: tab.id, start: tab.offset, offset: tab.offset });
                void stashApi.setRailInteracting(true).catch(() => {});
              }}
              onDragMove={(delta) =>
                setDrag((current) =>
                  current && current.id === tab.id
                    ? { ...current, offset: clampOffset(current.start + delta) }
                    : current
                )
              }
              onDragEnd={finishDrag}
            />
          </div>
        );
      })}
    </div>
  );
}
