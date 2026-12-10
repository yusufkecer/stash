export type EdgeSide = "left" | "right" | "top";

export interface RectBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ScreenRect extends RectBounds {
  /** Usable area excluding OS chrome (menu bar, Dock, taskbar). Defaults to full bounds when omitted. */
  workArea?: RectBounds;
  /** Physical-to-logical scale factor (e.g. 2 on Retina displays); defaults to 1. */
  scaleFactor?: number;
}

/** How close (in logical points; scaled by monitor.scaleFactor) the pointer must get to a screen edge to dock there. */
export const EDGE_DOCK_THRESHOLD = 6;

/**
 * Returns the outer screen edge (left, right or top) the pointer has been pushed against.
 * Full monitor bounds (`x, y, width, height`) are used for monitor ownership and multi-monitor
 * seam detection so taskbars, Docks, and menu bars never create false outer edges. Dock edge
 * distances are measured against `workArea` (defaulting to full bounds), so pushing into the
 * macOS menu bar (`cursor.y < workArea.y`) still resolves the monitor and triggers top docking.
 * In a corner the nearest edge wins.
 */
export function detectOuterEdge(
  cursor: { x: number; y: number },
  monitors: ScreenRect[],
  threshold = EDGE_DOCK_THRESHOLD
): EdgeSide | null {
  const monitor = monitors.find(
    (m) =>
      cursor.x >= m.x &&
      cursor.x < m.x + m.width &&
      cursor.y >= m.y &&
      cursor.y < m.y + m.height
  );
  if (!monitor) return null;

  const overlapsVertically = (other: ScreenRect) =>
    other.y < monitor.y + monitor.height && other.y + other.height > monitor.y;
  const overlapsHorizontally = (other: ScreenRect) =>
    other.x < monitor.x + monitor.width && other.x + other.width > monitor.x;
  const others = monitors.filter((m) => m !== monitor);
  const hasNeighbourOnLeft = others.some(
    (m) => Math.abs(m.x + m.width - monitor.x) <= 1 && overlapsVertically(m)
  );
  const hasNeighbourOnRight = others.some(
    (m) => Math.abs(m.x - (monitor.x + monitor.width)) <= 1 && overlapsVertically(m)
  );
  const hasNeighbourAbove = others.some(
    (m) => Math.abs(m.y + m.height - monitor.y) <= 1 && overlapsHorizontally(m)
  );

  const scale = monitor.scaleFactor && monitor.scaleFactor > 0 ? monitor.scaleFactor : 1;
  const effectiveThreshold = threshold * scale;
  const wa = monitor.workArea ?? monitor;

  const candidates: Array<[EdgeSide, number, number]> = [];
  const fromLeft = cursor.x - wa.x;
  const fromRight = wa.x + wa.width - 1 - cursor.x;
  const fromTop = cursor.y - wa.y;
  const fullLeft = cursor.x - monitor.x;
  const fullRight = monitor.x + monitor.width - 1 - cursor.x;
  const fullTop = cursor.y - monitor.y;
  if (fromLeft <= effectiveThreshold && !hasNeighbourOnLeft) {
    candidates.push(["left", Math.max(0, fromLeft), fullLeft]);
  }
  if (fromRight <= effectiveThreshold && !hasNeighbourOnRight) {
    candidates.push(["right", Math.max(0, fromRight), fullRight]);
  }
  if (fromTop <= effectiveThreshold && !hasNeighbourAbove) {
    candidates.push(["top", Math.max(0, fromTop), fullTop]);
  }
  if (candidates.length === 0) return null;
  candidates.sort((a, b) => a[1] - b[1] || a[2] - b[2]);
  return candidates[0][0];
}
