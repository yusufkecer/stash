import { useEffect, useRef, useState } from "react";

import { useAppLocale } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import type { DockSide, RailSnapshot } from "@/lib/types";
import { SideNoteTab } from "@/windows/note/SideNoteTab";

/** Edge tab size and the free space kept at both ends of the edge (match the backend). */
export const RAIL_TAB_HEIGHT = 196;
export const RAIL_EDGE_MARGIN = 48;

function sideFromUrl(): DockSide {
  return new URLSearchParams(window.location.search).get("side") === "left" ? "left" : "right";
}

/**
 * One transparent strip along a screen edge that draws every tucked note tab on that edge.
 * Tucked notes have no windows of their own: clicking a tab opens the note beside the edge.
 */
export function RailApp() {
  const { locale } = useAppLocale();
  const [snapshot, setSnapshot] = useState<RailSnapshot | null>(null);
  const [drag, setDrag] = useState<{ id: string; startY: number; y: number } | null>(null);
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
    return () => {
      active = false;
      unlisten?.();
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
  const clampY = (y: number) => {
    const max = Math.max(RAIL_EDGE_MARGIN, window.innerHeight - RAIL_TAB_HEIGHT - RAIL_EDGE_MARGIN);
    return Math.min(max, Math.max(RAIL_EDGE_MARGIN, y));
  };

  const finishDrag = () => {
    const current = dragRef.current;
    if (!current) return;
    setDrag(null);
    if (current.y !== current.startY) {
      // Keep the tab where it was dropped until the backend's update comes back
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              tabs: prev.tabs.map((tab) => (tab.id === current.id ? { ...tab, y: current.y } : tab)),
            }
          : prev
      );
      void stashApi.moveRailTab(current.id, current.y).catch(() => {});
    }
    void stashApi.setRailInteracting(false).catch(() => {});
  };

  return (
    <div className="relative h-screen w-screen select-none overflow-hidden">
      {snapshot?.tabs.map((tab) => {
        const y = drag?.id === tab.id ? drag.y : tab.y;
        return (
          <div
            key={tab.id}
            data-testid={`rail-tab-${tab.id}`}
            className="absolute left-0 w-full"
            style={{ top: y, height: RAIL_TAB_HEIGHT }}
          >
            <SideNoteTab
              theme={getTheme(tab.color)}
              locale={locale}
              title={tab.title}
              opacity={tab.opacity}
              side={side}
              onOpen={() => void stashApi.setDockOpen(tab.id, true).catch(() => {})}
              onUndock={() => void stashApi.setDocked(tab.id, null).catch(() => {})}
              onDragStart={() => {
                setDrag({ id: tab.id, startY: tab.y, y: tab.y });
                void stashApi.setRailInteracting(true).catch(() => {});
              }}
              onDragMove={(deltaY) =>
                setDrag((current) =>
                  current && current.id === tab.id
                    ? { ...current, y: clampY(current.startY + deltaY) }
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
