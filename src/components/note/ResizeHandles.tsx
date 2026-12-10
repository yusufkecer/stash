import type { PointerEvent as ReactPointerEvent } from "react";

import { isSecondaryClick } from "@/lib/platform";
import type { ResizeDirection } from "@/lib/tauri";
import { stashApi } from "@/lib/tauri";
import type { DockSide } from "@/lib/types";

interface ResizeHandlesProps {
  /** The edge a docked note sits against: no handles on that side */
  dockSide: DockSide | null;
  /** Grip color */
  color: string;
  /** The grip shows more clearly while the pointer is over the note */
  isHovered: boolean;
}

interface Handle {
  dir: ResizeDirection;
  className: string;
  cursor: string;
}

const EDGE = 5;
/** Bottom corners are easy to grab; the top ones stay clear of the title bar buttons */
const CORNER = 14;
const TOP_CORNER = 10;

// Thin strips along the note's own borders and squares in its corners. They sit inside
// the visible note, so it resizes from exactly where its border and corners are drawn.
const HANDLES: Handle[] = [
  { dir: "North", className: "top-0 inset-x-0", cursor: "ns-resize" },
  { dir: "South", className: "bottom-0 inset-x-0", cursor: "ns-resize" },
  { dir: "West", className: "left-0 inset-y-0", cursor: "ew-resize" },
  { dir: "East", className: "right-0 inset-y-0", cursor: "ew-resize" },
  { dir: "NorthWest", className: "top-0 left-0", cursor: "nwse-resize" },
  { dir: "NorthEast", className: "top-0 right-0", cursor: "nesw-resize" },
  { dir: "SouthWest", className: "bottom-0 left-0", cursor: "nesw-resize" },
  { dir: "SouthEast", className: "bottom-0 right-0", cursor: "nwse-resize" },
];

/** Which directions a note against `side` can be resized in: never off its edge. */
export function resizeDirections(side: DockSide | null): ResizeDirection[] {
  const blocked = side === "right" ? "East" : side === "left" ? "West" : side === "top" ? "North" : null;
  return HANDLES.map((h) => h.dir).filter((dir) => !blocked || !dir.includes(blocked));
}

export function ResizeHandles({ dockSide, color, isHovered }: ResizeHandlesProps) {
  const allowed = resizeDirections(dockSide);
  // The grip goes in the bottom corner away from the edge
  const gripDir: ResizeDirection = dockSide === "right" ? "SouthWest" : "SouthEast";

  const start = (dir: ResizeDirection) => (e: ReactPointerEvent) => {
    if (isSecondaryClick(e)) return;
    e.preventDefault();
    e.stopPropagation();
    void stashApi.startWindowResize(dir);
  };

  return (
    <>
      {HANDLES.filter((h) => allowed.includes(h.dir)).map((h) => {
        const isCorner = h.dir.length > 5;
        const corner = h.dir.startsWith("North") ? TOP_CORNER : CORNER;
        const size = isCorner
          ? { width: corner, height: corner }
          : h.dir === "North" || h.dir === "South"
            ? { height: EDGE }
            : { width: EDGE };
        return (
          <div
            key={h.dir}
            data-testid={`resize-${h.dir}`}
            aria-hidden
            onPointerDown={start(h.dir)}
            className={`absolute ${h.className} ${isCorner ? "z-[62]" : "z-[61]"}`}
            style={{ ...size, cursor: h.cursor }}
          />
        );
      })}

      {allowed.includes(gripDir) && (
        <svg
          data-testid="resize-grip"
          aria-hidden
          width="10"
          height="10"
          viewBox="0 0 10 10"
          className={`pointer-events-none absolute bottom-[4px] z-[60] transition-opacity duration-150 ${
            gripDir === "SouthWest" ? "left-[4px] -scale-x-100" : "right-[4px]"
          }`}
          style={{ color, opacity: isHovered ? 0.7 : 0.35 }}
        >
          <path
            d="M9 3 L3 9 M9 6.5 L6.5 9"
            stroke="currentColor"
            strokeWidth="1.3"
            strokeLinecap="round"
          />
        </svg>
      )}
    </>
  );
}
