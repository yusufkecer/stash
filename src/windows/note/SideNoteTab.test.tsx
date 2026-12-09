import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import { SideNoteTab } from "./SideNoteTab";

describe("SideNoteTab", () => {
  it("reports vertical grip drags and the open / detach buttons", () => {
    const onOpen = vi.fn();
    const onUndock = vi.fn();
    const onDragStart = vi.fn();
    const onDragMove = vi.fn();
    const onDragEnd = vi.fn();
    render(
      <SideNoteTab
        theme={getTheme("amber")}
        title="Market"
        opacity={0.9}
        side="right"
        onOpen={onOpen}
        onUndock={onUndock}
        onDragStart={onDragStart}
        onDragMove={onDragMove}
        onDragEnd={onDragEnd}
      />
    );

    const grip = screen.getByTitle("Kenar boyunca kaydırmak için tut ve sürükle");
    fireEvent.pointerDown(grip, { button: 0, pointerId: 1, screenY: 300 });
    fireEvent.pointerMove(grip, { pointerId: 1, screenY: 360 });
    fireEvent.pointerMove(grip, { pointerId: 2, screenY: 900 });
    fireEvent.pointerUp(grip, { pointerId: 1 });

    expect(onDragStart).toHaveBeenCalledTimes(1);
    expect(onDragMove).toHaveBeenCalledTimes(1);
    expect(onDragMove).toHaveBeenCalledWith(60);
    expect(onDragEnd).toHaveBeenCalledTimes(1);

    // Losing focus mid-drag (Alt+Tab) still ends the drag
    fireEvent.pointerDown(grip, { button: 0, pointerId: 3, screenY: 300 });
    fireEvent(window, new Event("blur"));
    expect(onDragEnd).toHaveBeenCalledTimes(2);
    fireEvent.pointerMove(grip, { pointerId: 3, screenY: 400 });
    expect(onDragMove).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByTitle("Notu aç"));
    fireEvent.click(screen.getByTitle("Kenardan ayır"));
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onUndock).toHaveBeenCalledTimes(1);
  });
});
