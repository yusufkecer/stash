import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { getTheme } from "@/lib/themes";
import { NoteTitlebar } from "./NoteTitlebar";

type Props = Parameters<typeof NoteTitlebar>[0];

function setup(overrides: Partial<Props> = {}) {
  const props: Props = {
    theme: getTheme("amber"),
    title: "Alışveriş",
    isHovered: true,
    isPinned: false,
    isLocked: false,
    isObscured: false,
    isKeepOpen: false,
    isCollapsed: false,
    hasReminder: false,
    isReminderOpen: false,
    isAppearanceOpen: false,
    onNewNote: vi.fn(),
    onOpenHub: vi.fn(),
    onTogglePin: vi.fn(),
    onToggleLock: vi.fn(),
    onToggleObscured: vi.fn(),
    onToggleKeepOpen: vi.fn(),
    onToggleCollapse: vi.fn(),
    onToggleReminder: vi.fn(),
    onToggleAppearance: vi.fn(),
    onClose: vi.fn(),
    ...overrides,
  };
  const view = render(<NoteTitlebar {...props} />);
  return { props, ...view };
}

describe("NoteTitlebar", () => {
  it("runs each control's action", () => {
    const { props } = setup();

    fireEvent.click(screen.getByTitle("Her Zaman Üstte Tut"));
    fireEvent.click(screen.getByTitle("Düzenlemeyi Kilitle (Ctrl+L)"));
    fireEvent.click(screen.getByTitle("İçeriği gizle"));
    fireEvent.click(screen.getByTitle("Daralt (Ctrl+M)"));
    fireEvent.click(screen.getByTitle("Notu Gizle (Hub'dan geri açılabilir)"));

    expect(props.onTogglePin).toHaveBeenCalledTimes(1);
    expect(props.onToggleLock).toHaveBeenCalledTimes(1);
    expect(props.onToggleObscured).toHaveBeenCalledTimes(1);
    expect(props.onToggleCollapse).toHaveBeenCalledTimes(1);
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it("marks the eye as pressed while the note is hidden and offers to stop hiding", () => {
    const { props } = setup({ isObscured: true });

    const eye = screen.getByTitle("Gizlemeyi kapat");
    expect(eye).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(eye);
    expect(props.onToggleObscured).toHaveBeenCalledTimes(1);
  });

  it("leaves the eye out when the note cannot be hidden", () => {
    setup({ onToggleObscured: undefined });
    expect(screen.queryByTitle("İçeriği gizle")).not.toBeInTheDocument();
  });

  it("shows quiet hints for pinned, locked and hidden notes while not hovered", () => {
    setup({ isHovered: false, isPinned: true, isLocked: true, isObscured: true });

    // Three small status icons next to the accent dot, the controls faded out
    expect(screen.getByTestId("titlebar-hints").querySelectorAll("svg")).toHaveLength(3);
  });

  it("collapsed: a narrow pill with the title, expand and close only", () => {
    const { props } = setup({ isCollapsed: true });

    const header = screen.getByText("Alışveriş").closest("header")!;
    expect(within(header).queryByTitle("Her Zaman Üstte Tut")).not.toBeInTheDocument();
    expect(within(header).queryByTitle("İçeriği gizle")).not.toBeInTheDocument();
    expect(within(header).queryByTitle("Düzenlemeyi Kilitle (Ctrl+L)")).not.toBeInTheDocument();
    fireEvent.click(within(header).getByTitle("Genişlet (Ctrl+M)"));
    expect(props.onToggleCollapse).toHaveBeenCalledTimes(1);
    expect(within(header).getByTitle("Notu Gizle (Hub'dan geri açılabilir)")).toBeInTheDocument();
    // The pill fills its window's height
    expect(header.className).toContain("flex-1");
  });

  it("collapses or expands on a double click on the bar, but not on a button", () => {
    const { props } = setup();
    const header = screen.getByTitle("Her Zaman Üstte Tut").closest("header")!;

    fireEvent.doubleClick(screen.getByTitle("Her Zaman Üstte Tut"));
    expect(props.onToggleCollapse).not.toHaveBeenCalled();
    fireEvent.doubleClick(header);
    expect(props.onToggleCollapse).toHaveBeenCalledTimes(1);
  });

  it("hides the close button of a keep-open note", () => {
    setup({ isKeepOpen: true });
    expect(screen.queryByTitle("Notu Gizle (Hub'dan geri açılabilir)")).not.toBeInTheDocument();
  });
});
