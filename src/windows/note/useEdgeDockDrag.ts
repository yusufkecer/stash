import { useCallback, useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";

import { detectOuterEdge, type EdgeSide, type ScreenRect } from "@/lib/edgeDock";
import { isMacOS } from "@/lib/platform";
import { stashApi } from "@/lib/tauri";

/** Pointer travel (logical points on macOS; scaled by devicePixelRatio on Windows/Linux) before a press counts as a drag. */
const DRAG_START_DISTANCE = 4;

interface DragState {
  pointerId: number;
  startCursor: { x: number; y: number } | null;
  offset: { x: number; y: number } | null;
  monitors: ScreenRect[];
  primaryScale: number;
  moved: boolean;
  edge: EdgeSide | null;
}

/**
 * Drags the note window by its header (following the real cursor in unified logical points on
 * macOS or physical pixels on Windows/Linux, so it works across mixed-DPI monitors) and reports
 * when the pointer is pushed against an outer screen edge. Releasing there docks the note there.
 */
export function useEdgeDockDrag(onDock: (side: EdgeSide) => void) {
  const dragRef = useRef<DragState | null>(null);
  const [edgeHint, setEdgeHint] = useState<EdgeSide | null>(null);
  const onDockRef = useRef(onDock);
  onDockRef.current = onDock;

  const step = useCallback(async (drag: DragState) => {
    const cursor = await stashApi.getCursorPosition(drag.primaryScale);
    if (dragRef.current !== drag || !cursor || !drag.offset || !drag.startCursor) return;

    if (!drag.moved) {
      const dx = cursor.x - drag.startCursor.x;
      const dy = cursor.y - drag.startCursor.y;
      const minDistance = isMacOS()
        ? DRAG_START_DISTANCE
        : DRAG_START_DISTANCE * (window.devicePixelRatio || 1);
      if (Math.hypot(dx, dy) < minDistance) return;
      drag.moved = true;
    }

    await stashApi.setWindowPhysicalPosition(cursor.x - drag.offset.x, cursor.y - drag.offset.y);
    const edge = detectOuterEdge(cursor, drag.monitors);
    if (edge !== drag.edge) {
      drag.edge = edge;
      setEdgeHint(edge);
    }
  }, []);

  const loop = useCallback(
    (drag: DragState) => {
      if (dragRef.current !== drag) return;
      void step(drag).finally(() => {
        if (dragRef.current === drag) requestAnimationFrame(() => loop(drag));
      });
    },
    [step]
  );

  const onPointerDown = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => {
      e.currentTarget.setPointerCapture?.(e.pointerId);
      const drag: DragState = {
        pointerId: e.pointerId,
        startCursor: null,
        offset: null,
        monitors: [],
        primaryScale: 1,
        moved: false,
        edge: null,
      };
      dragRef.current = drag;
      void Promise.all([
        stashApi.getCursorPosition(),
        stashApi.getWindowPhysicalPosition(),
        stashApi.getMonitorRects(),
        stashApi.getPrimaryMonitorScale(),
      ]).then(([cursor, pos, monitors, primaryScale]) => {
        if (dragRef.current !== drag || !cursor || !pos) return;
        drag.startCursor = cursor;
        drag.offset = { x: cursor.x - pos.x, y: cursor.y - pos.y };
        drag.monitors = monitors;
        drag.primaryScale = primaryScale;
        loop(drag);
      });
    },
    [loop]
  );

  const finish = useCallback((e: ReactPointerEvent<HTMLElement>, cancelled: boolean) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    dragRef.current = null;
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
      e.currentTarget.releasePointerCapture?.(e.pointerId);
    }
    setEdgeHint(null);
    if (cancelled || !drag.moved) return;
    // Decide from where the pointer was released, not from the last animation frame
    void stashApi.getCursorPosition(drag.primaryScale).then((cursor) => {
      const edge = cursor ? detectOuterEdge(cursor, drag.monitors) : drag.edge;
      if (edge) onDockRef.current(edge);
    });
  }, []);

  const onPointerUp = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => finish(e, false),
    [finish]
  );
  const onPointerCancel = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => finish(e, true),
    [finish]
  );

  useEffect(() => {
    // The loop follows the cursor, not the mouse button: without a pointerup (focus moved
    // away, capture lost) it must still stop, or the note would trail the cursor
    const abandon = () => {
      if (!dragRef.current) return;
      dragRef.current = null;
      setEdgeHint(null);
    };
    window.addEventListener("blur", abandon);
    return () => {
      window.removeEventListener("blur", abandon);
      dragRef.current = null;
    };
  }, []);

  return {
    edgeHint,
    onPointerDown,
    onPointerUp,
    onPointerCancel,
    onLostPointerCapture: onPointerCancel,
  };
}
