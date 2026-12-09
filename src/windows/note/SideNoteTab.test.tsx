import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import { SideNoteTab } from "./SideNoteTab";

function setup(side: "left" | "right" | "top") {
  const handlers = {
    onOpen: vi.fn(),
    onMenu: vi.fn(),
    onDragStart: vi.fn(),
    onDragMove: vi.fn(),
    onDragEnd: vi.fn(),
  };
  render(
    <SideNoteTab theme={getTheme("amber")} title="Market" side={side} hasReminder {...handlers} />
  );
  return { tab: screen.getByRole("button"), ...handlers };
}

describe("SideNoteTab", () => {
  it("opens on click, shows its title and reminder bell, and opens its menu on right-click", () => {
    const { tab, onOpen, onMenu, onDragStart } = setup("right");
    expect(tab).toHaveTextContent("Market");
    expect(screen.getByLabelText("Hatırlatıcı kurulu")).toBeInTheDocument();

    // A press that barely moves is a click
    fireEvent.pointerDown(tab, { button: 0, pointerId: 1, screenY: 300 });
    fireEvent.pointerMove(tab, { pointerId: 1, screenY: 302 });
    fireEvent.pointerUp(tab, { pointerId: 1 });
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onDragStart).not.toHaveBeenCalled();

    fireEvent.contextMenu(tab);
    expect(onMenu).toHaveBeenCalledTimes(1);
  });

  it("drags along its edge instead of opening: vertically on a side, horizontally on top", () => {
    const side = setup("right");
    fireEvent.pointerDown(side.tab, { button: 0, pointerId: 1, screenX: 10, screenY: 300 });
    fireEvent.pointerMove(side.tab, { pointerId: 1, screenX: 200, screenY: 360 });
    fireEvent.pointerUp(side.tab, { pointerId: 1 });
    expect(side.onDragStart).toHaveBeenCalledTimes(1);
    expect(side.onDragMove).toHaveBeenLastCalledWith(60);
    expect(side.onDragEnd).toHaveBeenCalledTimes(1);
    expect(side.onOpen).not.toHaveBeenCalled();
  });

  it("uses the horizontal axis on the top edge", () => {
    const top = setup("top");
    fireEvent.pointerDown(top.tab, { button: 0, pointerId: 1, screenX: 100, screenY: 5 });
    fireEvent.pointerMove(top.tab, { pointerId: 1, screenX: 180, screenY: 40 });
    expect(top.onDragMove).toHaveBeenLastCalledWith(80);
  });

  it("ends a drag when the window loses focus", () => {
    const { tab, onDragEnd, onDragMove } = setup("left");
    fireEvent.pointerDown(tab, { button: 0, pointerId: 3, screenY: 300 });
    fireEvent.pointerMove(tab, { pointerId: 3, screenY: 340 });
    fireEvent(window, new Event("blur"));
    expect(onDragEnd).toHaveBeenCalledTimes(1);
    fireEvent.pointerMove(tab, { pointerId: 3, screenY: 400 });
    expect(onDragMove).toHaveBeenCalledTimes(1);
  });

  it("ignores Ctrl+Click on macOS so context menu does not also open or drag the tab", () => {
    const platformSpy = vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    try {
      const { tab, onOpen, onDragStart } = setup("right");
      fireEvent.pointerDown(tab, { button: 0, ctrlKey: true, pointerId: 5, screenY: 300 });
      fireEvent.pointerUp(tab, { button: 0, ctrlKey: true, pointerId: 5 });
      expect(onOpen).not.toHaveBeenCalled();
      expect(onDragStart).not.toHaveBeenCalled();
    } finally {
      platformSpy.mockRestore();
    }
  });
});
