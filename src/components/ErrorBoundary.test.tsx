import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { stashApi } from "@/lib/tauri";
import { ErrorBoundary } from "./ErrorBoundary";

function Broken(): never {
  throw new Error("Editor failed to start");
}

describe("ErrorBoundary", () => {
  beforeEach(() => {
    // React logs caught render errors; keep the test output clean
    vi.spyOn(console, "error").mockImplementation(() => {});
  });
  afterEach(() => {
    vi.restoreAllMocks();
    document.documentElement.lang = "tr";
  });

  it("renders its children when nothing fails", () => {
    render(
      <ErrorBoundary>
        <p>Not içeriği</p>
      </ErrorBoundary>
    );
    expect(screen.getByText("Not içeriği")).toBeInTheDocument();
  });

  it("shows the error with reload and close instead of a blank window, and shows the window", () => {
    const reveal = vi.spyOn(stashApi, "revealCurrentWindow").mockResolvedValue(true);
    const close = vi.spyOn(stashApi, "closeCurrentWindow").mockResolvedValue();
    render(
      <ErrorBoundary>
        <Broken />
      </ErrorBoundary>
    );

    expect(screen.getByText("Pencere yüklenirken bir hata oluştu")).toBeInTheDocument();
    expect(screen.getByText("Editor failed to start")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Yeniden Yükle" })).toBeInTheDocument();
    // A window hidden until painted is shown, so the error is not invisible
    expect(reveal).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Kapat" }));
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("speaks English in an English window", () => {
    document.documentElement.lang = "en";
    vi.spyOn(stashApi, "revealCurrentWindow").mockResolvedValue(true);
    render(
      <ErrorBoundary>
        <Broken />
      </ErrorBoundary>
    );
    expect(screen.getByText("Something went wrong loading this window")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reload" })).toBeInTheDocument();
  });
});
