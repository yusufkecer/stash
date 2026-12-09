export type EdgeSide = "left" | "right";

export interface ScreenRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** How close (in physical pixels) the pointer must get to a screen edge to dock there. */
export const EDGE_DOCK_THRESHOLD = 6;

/**
 * Returns the outer screen edge the pointer has been pushed against, if any.
 * All values are physical pixels in the global desktop space. An edge that touches another
 * monitor (the seam between two screens) never counts, so a note can still be dragged across.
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
  const hasNeighbourOnLeft = monitors.some(
    (m) => m !== monitor && m.x + m.width === monitor.x && overlapsVertically(m)
  );
  const hasNeighbourOnRight = monitors.some(
    (m) => m !== monitor && m.x === monitor.x + monitor.width && overlapsVertically(m)
  );

  if (cursor.x <= monitor.x + threshold && !hasNeighbourOnLeft) return "left";
  if (cursor.x >= monitor.x + monitor.width - 1 - threshold && !hasNeighbourOnRight) {
    return "right";
  }
  return null;
}
