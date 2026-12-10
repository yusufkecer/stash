import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { ResizeHandles, resizeDirections } from "./ResizeHandles";

describe("ResizeHandles", () => {
  it("never resizes a docked note off its edge", () => {
    expect(resizeDirections(null)).toHaveLength(8);
    expect(resizeDirections("right")).toEqual(["North", "South", "West", "NorthWest", "SouthWest"]);
    expect(resizeDirections("left")).toEqual(["North", "South", "East", "NorthEast", "SouthEast"]);
    expect(resizeDirections("top")).toEqual(["South", "West", "East", "SouthWest", "SouthEast"]);
  });

  it("resizes from the corner it is grabbed by, with the grip in the corner away from the edge", () => {
    const resize = vi.spyOn(stashApi, "startWindowResize").mockResolvedValue();
    const { rerender } = render(<ResizeHandles dockSide={null} color="#888" isHovered={false} />);

    fireEvent.pointerDown(screen.getByTestId("resize-SouthEast"), { button: 0 });
    expect(resize).toHaveBeenCalledWith("SouthEast");
    // A right click is left alone
    fireEvent.pointerDown(screen.getByTestId("resize-East"), { button: 2 });
    expect(resize).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("resize-grip").getAttribute("class")).toContain("right-[4px]");

    rerender(<ResizeHandles dockSide="right" color="#888" isHovered />);
    expect(screen.queryByTestId("resize-SouthEast")).not.toBeInTheDocument();
    expect(screen.getByTestId("resize-grip").getAttribute("class")).toContain("left-[4px]");

    // macOS Ctrl+Click (context click) must not start a resize
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    fireEvent.pointerDown(screen.getByTestId("resize-West"), { button: 0, ctrlKey: true });
    expect(resize).toHaveBeenCalledTimes(1);

    platformSpy.mockRestore();
    resize.mockRestore();
  });
});
