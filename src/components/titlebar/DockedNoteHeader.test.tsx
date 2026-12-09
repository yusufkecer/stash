import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import type { DockSide } from "@/lib/types";
import { DockedNoteHeader } from "./DockedNoteHeader";

type Props = Parameters<typeof DockedNoteHeader>[0];

function setup(overrides: Partial<Props> = {}) {
  const props: Props = {
    theme: getTheme("sky"),
    title: "Sürüm listesi",
    side: "right",
    isLocked: false,
    isObscured: false,
    isKeepOpen: false,
    hasReminder: false,
    isReminderOpen: false,
    isAppearanceOpen: false,
    onTuck: vi.fn(),
    onUndock: vi.fn(),
    onNewNote: vi.fn(),
    onToggleLock: vi.fn(),
    onToggleObscured: vi.fn(),
    onToggleReminder: vi.fn(),
    onToggleAppearance: vi.fn(),
    onClose: vi.fn(),
    ...overrides,
  };
  render(<DockedNoteHeader {...props} />);
  return props;
}

describe("DockedNoteHeader", () => {
  it("shows the title chip and runs each chip's action", () => {
    const props = setup();

    expect(screen.getByText("Sürüm listesi")).toBeInTheDocument();
    fireEvent.click(screen.getByTitle("Kenara geri kapat (Esc)"));
    fireEvent.click(screen.getByTitle("Yeni Not (Ctrl+Shift+N)"));
    fireEvent.click(screen.getByTitle("İçeriği gizle"));
    fireEvent.click(screen.getByTitle("Düzenlemeyi Kilitle (Ctrl+L)"));
    fireEvent.click(screen.getByTitle("Kenardan ayır"));
    fireEvent.click(screen.getByTitle("Notu Gizle (Hub'dan geri açılabilir)"));

    expect(props.onTuck).toHaveBeenCalledTimes(1);
    expect(props.onNewNote).toHaveBeenCalledTimes(1);
    expect(props.onToggleObscured).toHaveBeenCalledTimes(1);
    expect(props.onToggleLock).toHaveBeenCalledTimes(1);
    expect(props.onUndock).toHaveBeenCalledTimes(1);
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it("marks the eye chip as pressed while the note is hidden", () => {
    setup({ isObscured: true });
    expect(screen.getByTitle("Gizlemeyi kapat")).toHaveAttribute("aria-pressed", "true");
  });

  it("does nothing on a double click: only the arrow or Esc tucks the note", () => {
    const props = setup();
    fireEvent.doubleClick(screen.getByTestId("docked-header"));
    fireEvent.doubleClick(screen.getByText("Sürüm listesi"));
    expect(props.onTuck).not.toHaveBeenCalled();
  });

  it("names the note when it has no title, and keep-open notes have no close chip", () => {
    setup({ title: "  ", isKeepOpen: true });
    expect(screen.getByText("Başlıksız Not")).toBeInTheDocument();
    expect(screen.queryByTitle("Notu Gizle (Hub'dan geri açılabilir)")).not.toBeInTheDocument();
  });

  it.each<[DockSide, string]>([
    ["right", "lucide-chevron-right"],
    ["left", "lucide-chevron-left"],
    ["top", "lucide-chevron-up"],
  ])("points its tuck arrow toward the %s edge", (side, icon) => {
    setup({ side });
    const arrow = screen.getByTitle("Kenara geri kapat (Esc)").querySelector("svg")!;
    expect(arrow.getAttribute("class")).toContain(icon);
  });

  it("highlights the reminder and appearance chips while their menus are open", () => {
    setup({ hasReminder: true, isAppearanceOpen: true });
    const appearance = screen.getByTitle("Görünüm, Sekme, Kenara Sabitle & Arşiv");
    expect(appearance).toHaveAttribute("aria-pressed", "true");
    expect(appearance).toHaveAttribute("data-popover-toggle", "true");
  });
});
