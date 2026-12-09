import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import type { RailSnapshot, RailTab } from "@/lib/types";
import {
  RailApp,
  RAIL_EDGE_MARGIN,
  RAIL_TAB_CLICK_GUARD_MS,
  RAIL_TAB_LENGTH,
  RAIL_TAB_OPENING_MS,
} from "./RailApp";

const tab = (id: string, title: string, offset: number, color = "amber"): RailTab => ({
  id,
  title,
  color,
  opacity: 0.9,
  has_reminder: false,
  offset,
});

describe("RailApp — shared edge rail", () => {
  let pushUpdate: ((snapshot: RailSnapshot) => void) | null = null;

  beforeEach(() => {
    pushUpdate = null;
    vi.spyOn(stashApi, "getRailTabs").mockResolvedValue({
      side: "right",
      tabs: [tab("a", "Market", 120), tab("b", "Toplantı", 400, "blue")],
    });
    vi.spyOn(stashApi, "onRailUpdated").mockImplementation(async (handler) => {
      pushUpdate = handler;
      return () => {};
    });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 1000 });
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 1600 });
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("draws every tucked tab at its place and follows backend updates", async () => {
    render(<RailApp />);

    const first = await screen.findByTestId("rail-tab-a");
    expect(first).toHaveStyle({ top: "120px", height: `${RAIL_TAB_LENGTH}px` });
    expect(within(first).getByText("Market")).toBeInTheDocument();
    expect(screen.getByTestId("rail-tab-b")).toHaveStyle({ top: "400px" });
    // Each tab slides out of its own edge as it appears (the rail window has no animation),
    // once the window is revealed: a couple of frames after the tabs first render
    await waitFor(() => expect(first.className).toContain("rail-tab-in-right"));

    act(() => {
      pushUpdate?.({ side: "right", tabs: [tab("b", "Toplantı", 500, "blue")] });
    });
    expect(screen.queryByTestId("rail-tab-a")).not.toBeInTheDocument();
    expect(screen.getByTestId("rail-tab-b")).toHaveStyle({ top: "500px" });
  });

  it("lays tabs out along x on the top edge", async () => {
    vi.mocked(stashApi.getRailTabs).mockResolvedValue({
      side: "top",
      tabs: [tab("a", "Market", 300)],
    });
    render(<RailApp />);
    const top = await screen.findByTestId("rail-tab-a");
    expect(top).toHaveStyle({ left: "300px", width: `${RAIL_TAB_LENGTH}px` });
  });

  it("opens a note on click and offers open / detach on right-click", async () => {
    const open = vi.spyOn(stashApi, "setDockOpen").mockResolvedValue(undefined);
    const detach = vi
      .spyOn(stashApi, "setDocked")
      .mockResolvedValue(undefined as unknown as Awaited<ReturnType<typeof stashApi.setDocked>>);
    const menu = vi.spyOn(stashApi, "showContextMenu").mockResolvedValue(undefined);
    render(<RailApp />);

    const now = vi.spyOn(performance, "now").mockReturnValue(1_000);
    const button = within(await screen.findByTestId("rail-tab-a")).getByRole("button");
    const click = () => {
      fireEvent.pointerDown(button, { button: 0, pointerId: 1, screenY: 200 });
      fireEvent.pointerUp(button, { pointerId: 1 });
    };

    // A tab that just appeared (its note was tucked by the first click of a double-click)
    // ignores the second click instead of reopening the note
    click();
    expect(open).not.toHaveBeenCalled();

    now.mockReturnValue(1_000 + RAIL_TAB_CLICK_GUARD_MS + 1);
    click();
    expect(open).toHaveBeenCalledWith("a", true);

    // Clicking again while the note window starts up does not open it twice
    click();
    expect(open).toHaveBeenCalledTimes(1);
    now.mockReturnValue(1_000 + RAIL_TAB_CLICK_GUARD_MS + RAIL_TAB_OPENING_MS + 2);
    click();
    expect(open).toHaveBeenCalledTimes(2);

    // Opened (its tab goes away) and tucked again quickly: the returning tab opens on the
    // first click after its short guard, without waiting out the opening lock
    act(() => {
      pushUpdate?.({ side: "right", tabs: [tab("b", "Toplantı", 400, "blue")] });
    });
    const back = 1_000 + RAIL_TAB_CLICK_GUARD_MS + RAIL_TAB_OPENING_MS + 100;
    now.mockReturnValue(back);
    act(() => {
      pushUpdate?.({ side: "right", tabs: [tab("a", "Market", 120), tab("b", "Toplantı", 400, "blue")] });
    });
    const returned = within(await screen.findByTestId("rail-tab-a")).getByRole("button");
    now.mockReturnValue(back + RAIL_TAB_CLICK_GUARD_MS + 1);
    fireEvent.pointerDown(returned, { button: 0, pointerId: 2, screenY: 200 });
    fireEvent.pointerUp(returned, { pointerId: 2 });
    expect(open).toHaveBeenCalledTimes(3);

    fireEvent.contextMenu(returned);
    const items = menu.mock.calls[0][0];
    expect(items.map((item) => item.text)).toEqual(["Notu aç", "Kenardan ayır"]);
    items[1].action();
    expect(detach).toHaveBeenCalledWith("a", null);
  });

  it("ends the drag and gives the mouse back when the dragged tab disappears", async () => {
    const interacting = vi.spyOn(stashApi, "setRailInteracting").mockResolvedValue(undefined);
    vi.spyOn(stashApi, "moveRailTab").mockResolvedValue(undefined);
    render(<RailApp />);

    const button = within(await screen.findByTestId("rail-tab-a")).getByRole("button");
    fireEvent.pointerDown(button, { button: 0, pointerId: 1, screenY: 200 });
    fireEvent.pointerMove(button, { pointerId: 1, screenY: 240 });
    expect(interacting).toHaveBeenLastCalledWith(true);

    // The note was archived from the Hub while its tab was being dragged
    act(() => {
      pushUpdate?.({ side: "right", tabs: [tab("b", "Toplantı", 400, "blue")] });
    });
    await waitFor(() => expect(interacting).toHaveBeenLastCalledWith(false));
    expect(screen.queryByTestId("rail-tab-a")).not.toBeInTheDocument();
  });

  it("slides a tab along the edge, clamped to the margins, and saves where it lands", async () => {
    const interacting = vi.spyOn(stashApi, "setRailInteracting").mockResolvedValue(undefined);
    const move = vi.spyOn(stashApi, "moveRailTab").mockResolvedValue(undefined);
    const open = vi.spyOn(stashApi, "setDockOpen").mockResolvedValue(undefined);
    render(<RailApp />);

    const wrapper = await screen.findByTestId("rail-tab-a");
    const button = within(wrapper).getByRole("button");

    fireEvent.pointerDown(button, { button: 0, pointerId: 1, screenY: 200 });
    fireEvent.pointerMove(button, { pointerId: 1, screenY: 1200 });
    expect(interacting).toHaveBeenLastCalledWith(true);
    const maxOffset = 1000 - RAIL_TAB_LENGTH - RAIL_EDGE_MARGIN;
    expect(wrapper).toHaveStyle({ top: `${maxOffset}px` });

    fireEvent.pointerMove(button, { pointerId: 1, screenY: -500 });
    expect(wrapper).toHaveStyle({ top: `${RAIL_EDGE_MARGIN}px` });

    fireEvent.pointerMove(button, { pointerId: 1, screenY: 380 });
    fireEvent.pointerUp(button, { pointerId: 1 });

    await waitFor(() => expect(move).toHaveBeenCalledWith("a", 300));
    expect(interacting).toHaveBeenLastCalledWith(false);
    expect(wrapper).toHaveStyle({ top: "300px" });
    // A drag is not a click
    expect(open).not.toHaveBeenCalled();
  });
});
