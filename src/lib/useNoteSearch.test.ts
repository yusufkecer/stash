import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "./tauri";
import { useNoteSearch } from "./useNoteSearch";

describe("useNoteSearch", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("has no answer without a query", () => {
    const search = vi.spyOn(stashApi, "searchNotes");
    const { result } = renderHook(() => useNoteSearch("   ", 0));
    act(() => void vi.advanceTimersByTime(500));
    expect(result.current).toBeNull();
    expect(search).not.toHaveBeenCalled();
  });

  it("searches once the typing pauses, without the leading #", async () => {
    const search = vi.spyOn(stashApi, "searchNotes").mockResolvedValue(["a", "b"]);
    const { result, rerender } = renderHook(({ q }) => useNoteSearch(q, 0), {
      initialProps: { q: "#wo" },
    });
    rerender({ q: "#work" });
    expect(search).not.toHaveBeenCalled();

    await act(async () => {
      vi.advanceTimersByTime(130);
    });
    expect(search).toHaveBeenCalledTimes(1);
    expect(search).toHaveBeenCalledWith("work");
    expect(result.current).toEqual(new Set(["a", "b"]));
  });

  it("drops an old answer as soon as the query changes", async () => {
    vi.spyOn(stashApi, "searchNotes").mockResolvedValue(["a"]);
    const { result, rerender } = renderHook(({ q }) => useNoteSearch(q, 0), {
      initialProps: { q: "plan" },
    });
    await act(async () => {
      vi.advanceTimersByTime(130);
    });
    expect(result.current).toEqual(new Set(["a"]));

    rerender({ q: "plans" });
    expect(result.current).toBeNull();
  });

  it("searches again when the notes change", async () => {
    const search = vi.spyOn(stashApi, "searchNotes").mockResolvedValue([]);
    const { rerender } = renderHook(({ key }) => useNoteSearch("plan", key), {
      initialProps: { key: 0 },
    });
    await act(async () => {
      vi.advanceTimersByTime(130);
    });
    rerender({ key: 1 });
    await act(async () => {
      vi.advanceTimersByTime(130);
    });
    expect(search).toHaveBeenCalledTimes(2);
  });

  it("falls back to no answer when the search fails", async () => {
    vi.spyOn(stashApi, "searchNotes").mockRejectedValue(new Error("db busy"));
    const { result } = renderHook(() => useNoteSearch("plan", 0));
    await act(async () => {
      vi.advanceTimersByTime(130);
    });
    expect(result.current).toBeNull();
  });
});
