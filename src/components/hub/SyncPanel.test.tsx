import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getMessages } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";
import { getTheme } from "@/lib/themes";
import { SyncPanel } from "./SyncPanel";

const t = getMessages("tr");

function renderPanel(onToast = vi.fn()) {
  render(
    <SyncPanel theme={getTheme("amber")} t={t} formatAgo={() => "az önce"} onToast={onToast} />
  );
  return onToast;
}

async function signIn() {
  fireEvent.click(await screen.findByText(t.syncSignIn));
  expect(await screen.findByTestId("sync-user-code")).toHaveTextContent("ABCD-1234");
  // The mock approves the code on the second check, a second apart
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2100);
  });
}

describe("SyncPanel", () => {
  beforeEach(async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await stashApi.syncSignOut();
    await stashApi.syncConfigure({ repo: "" });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows sync as off in the footer until it is set up", async () => {
    renderPanel();
    expect(await screen.findByText(`· ${t.syncOff}`)).toBeInTheDocument();
  });

  it("signs in with a GitHub code, connects a private repo and syncs", async () => {
    const onToast = renderPanel();
    fireEvent.click(screen.getByRole("button", { name: t.syncTitle }));
    await signIn();
    expect(onToast).toHaveBeenCalledWith(t.toastSyncConnected);
    expect(await screen.findByText(t.syncAccount("stash-user"))).toBeInTheDocument();

    // Private repos come first
    const picker = (await screen.findByLabelText(t.syncPickRepo)) as HTMLSelectElement;
    expect(picker.value).toBe("stash-user/stash-notes");
    // Its open list follows the light theme, not Windows' dark mode (dark text on black)
    expect(picker.style.colorScheme).toBe("light");
    fireEvent.click(screen.getByText(t.syncConnect));
    expect(await screen.findByText("stash-user/stash-notes")).toBeInTheDocument();
    expect(screen.getByLabelText(t.syncEnabled)).toBeChecked();

    fireEvent.click(screen.getByText(t.syncNow));
    await waitFor(() =>
      expect(screen.getByText(`· ${t.syncDone("az önce")}`)).toBeInTheDocument()
    );
    expect(screen.getByText(t.syncSummary(1, 0))).toBeInTheDocument();
  });

  it("warns before connecting a public repo", async () => {
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: t.syncTitle }));
    await signIn();
    const picker = await screen.findByLabelText(t.syncPickRepo);
    fireEvent.change(picker, { target: { value: "stash-user/blog" } });
    expect(screen.getByText(t.syncPublicWarn)).toBeInTheDocument();
  });

  it("can cancel a sign-in", async () => {
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: t.syncTitle }));
    fireEvent.click(await screen.findByText(t.syncSignIn));
    expect(await screen.findByTestId("sync-user-code")).toBeInTheDocument();
    fireEvent.click(screen.getByText(t.syncCancel));
    expect(screen.queryByTestId("sync-user-code")).not.toBeInTheDocument();
    expect(screen.getByText(t.syncSignIn)).toBeInTheDocument();
  });
});
