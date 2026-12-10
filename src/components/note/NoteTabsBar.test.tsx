import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import { MAX_TABS_PER_NOTE, type NoteTab } from "@/lib/types";
import { NoteTabsBar } from "./NoteTabsBar";

function tabs(count: number): NoteTab[] {
  return Array.from({ length: count }, (_, i) => ({
    id: `t${i + 1}`,
    note_id: "n",
    title: `Sayfa ${i + 1}`,
    content: "",
    plain_text: "",
    position: i,
    updated_at: "2026-12-09T10:00:00.000Z",
  }));
}

type Props = Parameters<typeof NoteTabsBar>[0];

function setup(overrides: Partial<Props> = {}) {
  const props: Props = {
    theme: getTheme("lavender"),
    tabs: tabs(3),
    activeTabId: "t1",
    isLocked: false,
    onSelectTab: vi.fn(),
    onAddTab: vi.fn(),
    onRenameTab: vi.fn(),
    onDeleteTab: vi.fn(),
    ...overrides,
  };
  const view = render(<NoteTabsBar {...props} />);
  return { props, ...view };
}

const ADD = "Yeni Sekme Ekle (En fazla 5)";

describe("NoteTabsBar", () => {
  it("allows five pages: the add button goes away at the limit", () => {
    expect(MAX_TABS_PER_NOTE).toBe(5);
    const { rerender, props } = setup({ tabs: tabs(4) });
    fireEvent.click(screen.getByTitle(ADD));
    expect(props.onAddTab).toHaveBeenCalledTimes(1);

    rerender(<NoteTabsBar {...props} tabs={tabs(5)} />);
    expect(screen.queryByTitle(ADD)).not.toBeInTheDocument();
    expect(screen.getAllByText(/^Sayfa \d$/)).toHaveLength(5);
  });

  it("selects a tab on click and marks the active one", () => {
    const { props } = setup({ activeTabId: "t2" });
    fireEvent.click(screen.getByText("Sayfa 3"));
    expect(props.onSelectTab).toHaveBeenCalledWith("t3");
    expect(screen.getByText("Sayfa 2").closest("[data-active]")).toHaveAttribute("data-active", "true");
    expect(screen.getByText("Sayfa 1").closest("[data-active]")).toHaveAttribute("data-active", "false");
  });

  it("renames on double click: Enter saves, Escape cancels, blank names are ignored", () => {
    const { props } = setup();

    fireEvent.doubleClick(screen.getByText("Sayfa 2"));
    const input = screen.getByDisplayValue("Sayfa 2");
    // The tab being renamed keeps room for its input instead of shrinking
    expect(input.closest("[data-active]")!.className).toContain("shrink-0");
    fireEvent.change(input, { target: { value: "  Notlar  " } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(props.onRenameTab).toHaveBeenCalledWith("t2", "Notlar");

    fireEvent.doubleClick(screen.getByText("Sayfa 3"));
    fireEvent.change(screen.getByDisplayValue("Sayfa 3"), { target: { value: "Taslak" } });
    fireEvent.keyDown(screen.getByDisplayValue("Taslak"), { key: "Escape" });
    expect(props.onRenameTab).toHaveBeenCalledTimes(1);

    fireEvent.doubleClick(screen.getByText("Sayfa 1"));
    const first = screen.getByDisplayValue("Sayfa 1");
    fireEvent.change(first, { target: { value: "   " } });
    fireEvent.blur(first);
    expect(props.onRenameTab).toHaveBeenCalledTimes(1);
  });

  it("closes a tab without selecting it, and never the last one", () => {
    const { props, rerender } = setup();
    fireEvent.click(screen.getAllByTitle("Sekmeyi Kapat")[1]);
    expect(props.onDeleteTab).toHaveBeenCalledWith("t2");
    expect(props.onSelectTab).not.toHaveBeenCalled();

    rerender(<NoteTabsBar {...props} tabs={tabs(1)} />);
    expect(screen.queryByTitle("Sekmeyi Kapat")).not.toBeInTheDocument();
  });

  it("a locked note can switch tabs but not add, close or rename them", () => {
    const { props } = setup({ isLocked: true });
    expect(screen.queryByTitle(ADD)).not.toBeInTheDocument();
    expect(screen.queryByTitle("Sekmeyi Kapat")).not.toBeInTheDocument();
    fireEvent.doubleClick(screen.getByText("Sayfa 2"));
    expect(screen.queryByDisplayValue("Sayfa 2")).not.toBeInTheDocument();
    fireEvent.click(screen.getByText("Sayfa 2"));
    expect(props.onSelectTab).toHaveBeenCalledWith("t2");
  });

  it("scrolls sideways with the mouse wheel when the tabs do not fit", () => {
    setup({ tabs: tabs(5) });
    const strip = screen.getByTestId("note-tabs-strip");
    expect(strip.className).toContain("overscroll-x-none");
    Object.defineProperty(strip, "scrollWidth", { value: 400, configurable: true });
    Object.defineProperty(strip, "clientWidth", { value: 220, configurable: true });
    fireEvent.wheel(strip, { deltaY: 60, deltaX: 0 });
    expect(strip.scrollLeft).toBe(60);

    // Native horizontal trackpad scroll (|deltaX| >= |deltaY|) is left to the browser
    fireEvent.wheel(strip, { deltaX: 50, deltaY: 5 });
    expect(strip.scrollLeft).toBe(60);

    // Zoom gestures (Ctrl+Wheel / Cmd+Wheel / trackpad pinch) must not scroll the tab strip
    fireEvent.wheel(strip, { deltaY: 40, ctrlKey: true });
    fireEvent.wheel(strip, { deltaY: 40, metaKey: true });
    expect(strip.scrollLeft).toBe(60);
  });

  it("draws nothing for a note without tabs", () => {
    const { container } = setup({ tabs: [] });
    expect(container).toBeEmptyDOMElement();
  });
});
