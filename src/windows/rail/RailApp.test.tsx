import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import type { RailSnapshot } from "@/lib/types";
import { RailApp, RAIL_EDGE_MARGIN, RAIL_TAB_HEIGHT } from "./RailApp";

describe("RailApp — shared edge rail", () => {
  let pushUpdate: ((snapshot: RailSnapshot) => void) | null = null;

  beforeEach(() => {
    pushUpdate = null;
    vi.spyOn(stashApi, "getRailTabs").mockResolvedValue({
      side: "right",
      tabs: [
        { id: "a", title: "Market", color: "amber", opacity: 0.9, y: 120 },
        { id: "b", title: "Toplantı", color: "blue", opacity: 0.9, y: 400 },
      ],
    });
    vi.spyOn(stashApi, "onRailUpdated").mockImplementation(async (handler) => {
      pushUpdate = handler;
      return () => {};
    });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 1000 });
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("draws every tucked tab at its place and follows backend updates", async () => {
    render(<RailApp />);

    const first = await screen.findByTestId("rail-tab-a");
    expect(first).toHaveStyle({ top: "120px" });
    expect(within(first).getByText("Market")).toBeInTheDocument();
    expect(screen.getByTestId("rail-tab-b")).toHaveStyle({ top: "400px" });

    act(() => {
      pushUpdate?.({
        side: "right",
        tabs: [{ id: "b", title: "Toplantı", color: "blue", opacity: 0.9, y: 500 }],
      });
    });
    expect(screen.queryByTestId("rail-tab-a")).not.toBeInTheDocument();
    expect(screen.getByTestId("rail-tab-b")).toHaveStyle({ top: "500px" });
  });

  it("opens a note beside the edge and detaches it from its tab", async () => {
    const open = vi.spyOn(stashApi, "setDockOpen").mockResolvedValue(undefined);
    const detach = vi
      .spyOn(stashApi, "setDocked")
      .mockResolvedValue(undefined as unknown as Awaited<ReturnType<typeof stashApi.setDocked>>);
    render(<RailApp />);

    const tab = await screen.findByTestId("rail-tab-a");
    fireEvent.click(within(tab).getByTitle("Notu aç"));
    fireEvent.click(within(tab).getByTitle("Kenardan ayır"));

    expect(open).toHaveBeenCalledWith("a", true);
    expect(detach).toHaveBeenCalledWith("a", null);
  });

  it("ends the drag and gives the mouse back when the dragged tab disappears", async () => {
    const interacting = vi.spyOn(stashApi, "setRailInteracting").mockResolvedValue(undefined);
    vi.spyOn(stashApi, "moveRailTab").mockResolvedValue(undefined);
    render(<RailApp />);

    const tab = await screen.findByTestId("rail-tab-a");
    const grip = within(tab).getByTitle("Kenar boyunca kaydırmak için tut ve sürükle");
    fireEvent.pointerDown(grip, { button: 0, pointerId: 1, screenY: 200 });
    expect(interacting).toHaveBeenLastCalledWith(true);

    // The note was archived from the Hub while its tab was being dragged
    act(() => {
      pushUpdate?.({
        side: "right",
        tabs: [{ id: "b", title: "Toplantı", color: "blue", opacity: 0.9, y: 400 }],
      });
    });
    await waitFor(() => expect(interacting).toHaveBeenLastCalledWith(false));
    expect(screen.queryByTestId("rail-tab-a")).not.toBeInTheDocument();
  });

  it("slides a tab along the edge, clamped to the margins, and saves where it lands", async () => {
    const interacting = vi.spyOn(stashApi, "setRailInteracting").mockResolvedValue(undefined);
    const move = vi.spyOn(stashApi, "moveRailTab").mockResolvedValue(undefined);
    render(<RailApp />);

    const tab = await screen.findByTestId("rail-tab-a");
    const grip = within(tab).getByTitle("Kenar boyunca kaydırmak için tut ve sürükle");

    fireEvent.pointerDown(grip, { button: 0, pointerId: 1, screenY: 200 });
    expect(interacting).toHaveBeenLastCalledWith(true);

    fireEvent.pointerMove(grip, { pointerId: 1, screenY: 1200 });
    const maxY = 1000 - RAIL_TAB_HEIGHT - RAIL_EDGE_MARGIN;
    expect(tab).toHaveStyle({ top: `${maxY}px` });

    fireEvent.pointerMove(grip, { pointerId: 1, screenY: -500 });
    expect(tab).toHaveStyle({ top: `${RAIL_EDGE_MARGIN}px` });

    fireEvent.pointerMove(grip, { pointerId: 1, screenY: 380 });
    fireEvent.pointerUp(grip, { pointerId: 1 });

    await waitFor(() => expect(move).toHaveBeenCalledWith("a", 300));
    expect(interacting).toHaveBeenLastCalledWith(false);
    expect(tab).toHaveStyle({ top: "300px" });
  });
});
