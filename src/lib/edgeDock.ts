export type EdgeSide = "left" | "right" | "top";

export interface ScreenRect {
  x: number;
  y: number;
  width: number;
  height: number;
  /** Physical-to-logical scale factor (e.g. 2 on Retina displays); defaults to 1. */
  scaleFactor?: number;
}

/** How close (in logical points; scaled by monitor.scaleFactor) the pointer must get to a screen edge to dock there. */
export const EDGE_DOCK_THRESHOLD = 6;

/**
 * Returns the outer screen edge (left, right or top) the pointer has been pushed against.
 * All values are physical pixels in the global desktop space. An edge that touches another
 * monitor (the seam between two screens) never counts, so a note can still be dragged across.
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
    (m) => m.x + m.width === monitor.x && overlapsVertically(m)
  );
  const hasNeighbourOnRight = others.some(
    (m) => m.x === monitor.x + monitor.width && overlapsVertically(m)
  );
  const hasNeighbourAbove = others.some(
    (m) => m.y + m.height === monitor.y && overlapsHorizontally(m)
  );

  const scale = monitor.scaleFactor && monitor.scaleFactor > 0 ? monitor.scaleFactor : 1;
  const effectiveThreshold = threshold * scale;

  const candidates: Array<[EdgeSide, number]> = [];
  const fromLeft = cursor.x - monitor.x;
  const fromRight = monitor.x + monitor.width - 1 - cursor.x;
  const fromTop = cursor.y - monitor.y;
  if (fromLeft <= effectiveThreshold && !hasNeighbourOnLeft) candidates.push(["left", fromLeft]);
  if (fromRight <= effectiveThreshold && !hasNeighbourOnRight) candidates.push(["right", fromRight]);
  if (fromTop <= effectiveThreshold && !hasNeighbourAbove) candidates.push(["top", fromTop]);
  if (candidates.length === 0) return null;
  candidates.sort((a, b) => a[1] - b[1]);
  return candidates[0][0];
}
