import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import { ObscuredCover } from "./ObscuredCover";

describe("ObscuredCover", () => {
  it("says the note is hidden and shows it from its button", () => {
    const onReveal = vi.fn();
    render(<ObscuredCover theme={getTheme("amber")} onReveal={onReveal} />);

    expect(screen.getByText("Gizli not")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Göster" }));
    expect(onReveal).toHaveBeenCalledTimes(1);
  });

  it("also shows the note on a double click anywhere on the cover", () => {
    const onReveal = vi.fn();
    render(<ObscuredCover theme={getTheme("sky")} onReveal={onReveal} />);

    fireEvent.doubleClick(screen.getByTestId("obscured-cover"));
    expect(onReveal).toHaveBeenCalledTimes(1);
  });

  it("speaks the note's language and suits a dark theme", () => {
    render(<ObscuredCover theme={getTheme("midnight")} locale="en" onReveal={() => {}} />);

    expect(screen.getByText("Hidden note")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show" })).toBeInTheDocument();
    // Its frosted tint is the theme's own surface color
    const surface = getTheme("midnight").surfaceRgb;
    expect(screen.getByTestId("obscured-cover").style.background).toContain(surface);
  });
});
