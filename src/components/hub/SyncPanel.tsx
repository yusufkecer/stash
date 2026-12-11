import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Check,
  Cloud,
  CloudOff,
  Copy,
  ExternalLink,
  Github,
  Loader2,
  RefreshCw,
} from "lucide-react";

import type { Messages } from "@/lib/i18n";
import {
  stashApi,
  type SyncLoginCode,
  type SyncRepo,
  type SyncStatus,
} from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";

interface SyncPanelProps {
  theme: NoteTheme;
  t: Messages;
  /** "3 dk önce" from an ISO time */
  formatAgo: (iso: string) => string;
  onToast: (message: string) => void;
}

const INTERVALS = [1, 5, 15, 30, 60];

function errorText(error: unknown): string {
  return typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
}

/** The Hub footer's sync status, and its panel: GitHub sign-in, repo, and sync settings. */
export function SyncPanel({ theme, t, formatAgo, onToast }: SyncPanelProps) {
  const [status, setStatus] = useState<SyncStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [login, setLogin] = useState<SyncLoginCode | null>(null);
  const [loginNote, setLoginNote] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [repos, setRepos] = useState<SyncRepo[] | null>(null);
  const [pickingRepo, setPickingRepo] = useState(false);
  const [selectedRepo, setSelectedRepo] = useState("");
  const [newRepoName, setNewRepoName] = useState("stash-notes");
  const [deviceDraft, setDeviceDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);

  const applyStatus = useCallback((next: SyncStatus) => {
    setStatus(next);
    setDeviceDraft((draft) => draft || next.device_name);
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void stashApi
      .syncGetStatus()
      .then((next) => {
        if (active) applyStatus(next);
      })
      .catch(() => {});
    void stashApi
      .onSyncStatus((next) => applyStatus(next))
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [applyStatus]);

  // Close on a click outside or Escape (a sign-in in progress carries on)
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  // While a code is shown, ask GitHub every few seconds whether it was approved
  useEffect(() => {
    if (!login) return;
    let cancelled = false;
    let timer: number | undefined;
    // Network drops are answered "pending" by the backend: the code's own lifetime ends it
    const deadline = Date.now() + login.expires_in * 1000;
    const check = async () => {
      if (Date.now() >= deadline) {
        setLogin(null);
        setLoginNote(t.syncExpired);
        return;
      }
      try {
        const { state: result, interval } = await stashApi.syncPollLogin();
        if (cancelled) return;
        if (result === "pending") {
          // GitHub may ask for slower checks: polling faster keeps it answering "slow down"
          const seconds = Math.max(interval || 0, login.interval);
          timer = window.setTimeout(() => void check(), seconds * 1000);
          return;
        }
        setLogin(null);
        if (result === "done") {
          setLoginNote(null);
          onToast(t.toastSyncConnected);
          applyStatus(await stashApi.syncGetStatus());
        } else {
          setLoginNote(result === "expired" ? t.syncExpired : t.syncDenied);
        }
      } catch (e) {
        if (cancelled) return;
        setLogin(null);
        setLoginNote(errorText(e));
      }
    };
    timer = window.setTimeout(() => void check(), login.interval * 1000);
    return () => {
      cancelled = true;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [login, applyStatus, onToast, t]);

  // "Eşitlendi · 3 dk önce" moves on by itself while nothing else re-renders the panel
  const [, setTick] = useState(0);
  const lastOk = status?.last_ok;
  useEffect(() => {
    if (!lastOk) return;
    const id = window.setInterval(() => setTick((n) => n + 1), 30_000);
    return () => window.clearInterval(id);
  }, [lastOk]);

  const needsRepo = !!status?.signed_in && (!status.repo || pickingRepo);

  // Load the account's repos when one has to be picked
  useEffect(() => {
    if (!open || !needsRepo || repos !== null) return;
    let active = true;
    stashApi
      .syncListRepos()
      .then((list) => {
        if (!active) return;
        setRepos(list);
        const firstPrivate = list.find((repo) => repo.private) ?? list[0];
        setSelectedRepo((current) => current || firstPrivate?.full_name || "");
      })
      .catch((e) => {
        if (active) {
          setRepos([]);
          setError(errorText(e));
        }
      });
    return () => {
      active = false;
    };
  }, [open, needsRepo, repos]);

  const run = async (task: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await task();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const startLogin = () =>
    run(async () => {
      setLoginNote(null);
      setCopied(false);
      setLogin(await stashApi.syncStartLogin());
    });

  const cancelLogin = () => {
    setLogin(null);
    void stashApi.syncCancelLogin().catch(() => {});
  };

  const copyCode = async () => {
    if (!login) return;
    try {
      await navigator.clipboard.writeText(login.user_code);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  const connectRepo = (fullName: string) =>
    run(async () => {
      applyStatus(await stashApi.syncConfigure({ repo: fullName, enabled: true }));
      setPickingRepo(false);
    });

  const createRepo = () =>
    run(async () => {
      const repo = await stashApi.syncCreateRepo(newRepoName.trim());
      applyStatus(await stashApi.syncConfigure({ repo: repo.full_name, enabled: true }));
      setPickingRepo(false);
      setRepos(null);
    });

  const configure = (settings: Parameters<typeof stashApi.syncConfigure>[0]) =>
    run(async () => {
      applyStatus(await stashApi.syncConfigure(settings));
    });

  const signOut = () =>
    run(async () => {
      applyStatus(await stashApi.syncSignOut());
      setRepos(null);
      setPickingRepo(false);
    });

  const enabled = !!status?.enabled && !!status.repo && !!status.signed_in;
  const running = !!status?.running;
  const failed = enabled && !!status?.last_error;
  const stateText = !enabled
    ? t.syncOff
    : running
      ? t.syncRunning
      : failed
        ? t.syncFailed
        : status?.last_ok
          ? t.syncDone(formatAgo(status.last_ok))
          : t.syncNever;

  const icon = running ? (
    <RefreshCw size={13} className="animate-spin" />
  ) : failed ? (
    <AlertCircle size={13} style={{ color: "#DC2626" }} />
  ) : enabled ? (
    <Cloud size={13} className="text-emerald-500" />
  ) : (
    <CloudOff size={13} className="opacity-60" />
  );

  const selected = repos?.find((repo) => repo.full_name === selectedRepo);
  const summary = status?.last_summary;
  const inputStyle = {
    backgroundColor: theme.isDark ? "rgba(255,255,255,0.06)" : "rgba(0,0,0,0.045)",
    color: theme.text,
    border: `1px solid ${theme.border}`,
    // Native parts (a select's open list) follow the note theme, not Windows' dark mode:
    // in a light theme a dark list showed the theme's dark text on black
    colorScheme: theme.isDark ? "dark" : "light",
  };
  const primaryButton =
    "flex h-7 cursor-pointer items-center justify-center gap-1.5 rounded-md px-3 text-[11px] font-semibold text-white transition-opacity disabled:cursor-default disabled:opacity-50";
  const quietButton =
    "flex h-7 cursor-pointer items-center justify-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium transition-colors disabled:cursor-default disabled:opacity-50";
  const sectionClass = "mt-2.5 border-t pt-2.5";

  return (
    <div ref={rootRef} className="relative" data-testid="sync-panel">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={`${t.syncTitle} · ${stateText}`}
        aria-label={t.syncTitle}
        aria-expanded={open}
        className="flex shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-1.5 py-1 whitespace-nowrap transition-colors"
        style={{ color: theme.muted, backgroundColor: open ? theme.activeBg : "transparent" }}
      >
        {icon}
        <span>{t.syncLabel}</span>
        {/* The icon already tells the state; the words fit only in a wider Hub */}
        <span className="hidden opacity-70 min-[900px]:inline">· {stateText}</span>
      </button>

      {open && (
        <div
          data-no-drag
          role="dialog"
          aria-label={t.syncTitle}
          className="absolute bottom-9 left-0 z-50 w-72 rounded-xl p-3 text-xs shadow-xl select-none"
          style={{
            backgroundColor: theme.popoverBg,
            border: `1px solid ${theme.border}`,
            color: theme.text,
            boxShadow: theme.isDark
              ? "0 14px 32px rgba(0,0,0,0.48)"
              : "0 12px 28px rgba(15,23,42,0.14)",
          }}
        >
          <div className="flex items-center gap-1.5 text-[12px] font-semibold">
            <Github size={13} />
            {t.syncTitle}
          </div>
          <p className="mt-1 text-[11px] leading-snug" style={{ color: theme.muted }}>
            {t.syncIntro}
          </p>

          {status && !status.available ? (
            <p className={sectionClass} style={{ borderColor: theme.border, color: theme.muted }}>
              {t.syncUnavailable}
            </p>
          ) : !status?.signed_in ? (
            <div className={sectionClass} style={{ borderColor: theme.border }}>
              {login ? (
                <>
                  <div className="text-[11px]" style={{ color: theme.muted }}>
                    {t.syncCodeHint}
                  </div>
                  <div
                    data-testid="sync-user-code"
                    className="my-2 rounded-lg py-2 text-center font-mono text-xl font-bold tracking-[0.2em] select-text"
                    style={inputStyle}
                  >
                    {login.user_code}
                  </div>
                  <div className="flex gap-1.5">
                    <button
                      type="button"
                      onClick={() => void copyCode()}
                      className={`${quietButton} flex-1`}
                      style={{ backgroundColor: theme.hoverBg, color: theme.text }}
                    >
                      {copied ? <Check size={12} /> : <Copy size={12} />}
                      {copied ? t.syncCopied : t.syncCopy}
                    </button>
                    <button
                      type="button"
                      onClick={() => void stashApi.openExternalUrl(login.verification_uri)}
                      className={`${quietButton} flex-1`}
                      style={{ backgroundColor: theme.hoverBg, color: theme.text }}
                    >
                      <ExternalLink size={12} />
                      {t.syncOpenPage}
                    </button>
                  </div>
                  <div className="mt-2 flex items-center justify-between">
                    <span className="flex items-center gap-1.5" style={{ color: theme.muted }}>
                      <Loader2 size={12} className="animate-spin" />
                      {t.syncWaiting}
                    </span>
                    <button
                      type="button"
                      onClick={cancelLogin}
                      className="cursor-pointer text-[11px] underline-offset-2 hover:underline"
                      style={{ color: theme.muted }}
                    >
                      {t.syncCancel}
                    </button>
                  </div>
                </>
              ) : (
                <>
                  {loginNote && (
                    <p className="mb-2 text-[11px]" style={{ color: "#DC2626" }}>
                      {loginNote}
                    </p>
                  )}
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void startLogin()}
                    className={`${primaryButton} w-full`}
                    style={{ backgroundColor: theme.accent }}
                  >
                    <Github size={13} />
                    {t.syncSignIn}
                  </button>
                </>
              )}
            </div>
          ) : (
            <>
              <div className="mt-2 text-[11px]" style={{ color: theme.muted }}>
                {t.syncAccount(status.account ?? "")}
              </div>

              {needsRepo ? (
                <div className={sectionClass} style={{ borderColor: theme.border }}>
                  <div className="mb-1.5 text-[11px] font-medium" style={{ color: theme.muted }}>
                    {t.syncPickRepo}
                  </div>
                  {repos === null ? (
                    <Loader2 size={14} className="animate-spin" style={{ color: theme.muted }} />
                  ) : repos.length === 0 ? (
                    <div className="text-[11px]" style={{ color: theme.muted }}>
                      {t.syncNoRepos}
                    </div>
                  ) : (
                    <div className="flex gap-1.5">
                      <select
                        aria-label={t.syncPickRepo}
                        value={selectedRepo}
                        onChange={(e) => setSelectedRepo(e.target.value)}
                        className="h-7 min-w-0 flex-1 rounded-md px-1.5 text-[11px] outline-none"
                        style={inputStyle}
                      >
                        {repos.map((repo) => (
                          <option key={repo.full_name} value={repo.full_name}>
                            {repo.full_name}
                            {repo.private ? "" : " (public)"}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        disabled={busy || !selectedRepo}
                        onClick={() => void connectRepo(selectedRepo)}
                        className={primaryButton}
                        style={{ backgroundColor: theme.accent }}
                      >
                        {t.syncConnect}
                      </button>
                    </div>
                  )}
                  {selected && !selected.private && (
                    <p className="mt-1.5 text-[11px]" style={{ color: "#DC2626" }}>
                      {t.syncPublicWarn}
                    </p>
                  )}

                  <div className="mb-1.5 mt-2.5 text-[11px] font-medium" style={{ color: theme.muted }}>
                    {t.syncNewRepo}
                  </div>
                  <div className="flex gap-1.5">
                    <input
                      aria-label={t.syncNewRepo}
                      value={newRepoName}
                      onChange={(e) => setNewRepoName(e.target.value)}
                      className="h-7 min-w-0 flex-1 rounded-md px-2 text-[11px] outline-none"
                      style={inputStyle}
                    />
                    <button
                      type="button"
                      disabled={busy || !newRepoName.trim()}
                      onClick={() => void createRepo()}
                      className={quietButton}
                      style={{ backgroundColor: theme.hoverBg, color: theme.text }}
                    >
                      {t.syncCreate}
                    </button>
                  </div>
                  {pickingRepo && (
                    <button
                      type="button"
                      onClick={() => setPickingRepo(false)}
                      className="mt-2 cursor-pointer text-[11px] underline-offset-2 hover:underline"
                      style={{ color: theme.muted }}
                    >
                      {t.syncCancel}
                    </button>
                  )}
                </div>
              ) : (
                <>
                  <div className={sectionClass} style={{ borderColor: theme.border }}>
                    <div className="mb-2 truncate font-mono text-[11px]" title={status.repo ?? ""}>
                      {status.repo}
                    </div>
                    <label className="flex cursor-pointer items-center justify-between">
                      <span>{t.syncEnabled}</span>
                      <input
                        type="checkbox"
                        checked={status.enabled}
                        disabled={busy}
                        onChange={(e) => void configure({ enabled: e.target.checked })}
                        className="h-3.5 w-3.5 cursor-pointer accent-emerald-500"
                      />
                    </label>
                    <div className="mt-2 flex items-center gap-2">
                      <label className="flex min-w-0 flex-1 flex-col gap-1">
                        <span className="text-[11px]" style={{ color: theme.muted }}>
                          {t.syncDevice}
                        </span>
                        <input
                          value={deviceDraft}
                          maxLength={40}
                          onChange={(e) => setDeviceDraft(e.target.value)}
                          onBlur={() => {
                            const name = deviceDraft.trim();
                            if (name && name !== status.device_name) {
                              void configure({ deviceName: name });
                            }
                          }}
                          className="h-7 rounded-md px-2 text-[11px] outline-none"
                          style={inputStyle}
                        />
                      </label>
                      <label className="flex flex-col gap-1">
                        <span className="text-[11px]" style={{ color: theme.muted }}>
                          {t.syncInterval}
                        </span>
                        <select
                          value={status.interval_min}
                          onChange={(e) => void configure({ intervalMin: Number(e.target.value) })}
                          className="h-7 rounded-md px-1.5 text-[11px] outline-none"
                          style={inputStyle}
                        >
                          {INTERVALS.map((minutes) => (
                            <option key={minutes} value={minutes}>
                              {t.syncMinutes(minutes)}
                            </option>
                          ))}
                        </select>
                      </label>
                    </div>
                  </div>

                  <div className={sectionClass} style={{ borderColor: theme.border }}>
                    <button
                      type="button"
                      disabled={!status.enabled || running}
                      onClick={() => void stashApi.syncNow()}
                      className={`${primaryButton} w-full`}
                      style={{ backgroundColor: theme.accent }}
                    >
                      <RefreshCw size={12} className={running ? "animate-spin" : ""} />
                      {running ? t.syncRunning : t.syncNow}
                    </button>
                    <div className="mt-2 text-[11px]" style={{ color: theme.muted }}>
                      {status.last_ok ? t.syncLast(formatAgo(status.last_ok)) : t.syncNever}
                    </div>
                    {summary && (summary.pushed > 0 || summary.pulled > 0) && (
                      <div className="mt-0.5 text-[11px]" style={{ color: theme.muted }}>
                        {t.syncSummary(summary.pushed, summary.pulled + summary.removed_here)}
                      </div>
                    )}
                    {summary && summary.conflicts > 0 && (
                      <div className="mt-1 text-[11px]" style={{ color: theme.accent }}>
                        {t.syncConflicts(summary.conflicts)}
                      </div>
                    )}
                    {summary && summary.skipped_large.length > 0 && (
                      <div className="mt-1 text-[11px]" style={{ color: theme.accent }}>
                        {t.syncSkipped(summary.skipped_large.length)}
                      </div>
                    )}
                    {summary && (summary.unreadable?.length ?? 0) > 0 && (
                      <div
                        className="mt-1 text-[11px]"
                        style={{ color: "#DC2626" }}
                        title={summary.unreadable.map((id) => `notes/${id}.json`).join(", ")}
                      >
                        {t.syncUnreadable(summary.unreadable.length)}
                      </div>
                    )}
                    {status.last_error && (
                      <div className="mt-1 text-[11px]" style={{ color: "#DC2626" }}>
                        {status.last_error}
                      </div>
                    )}
                  </div>

                  <div
                    className={`${sectionClass} flex items-center justify-between`}
                    style={{ borderColor: theme.border }}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        setPickingRepo(true);
                        setRepos(null);
                      }}
                      className="cursor-pointer text-[11px] underline-offset-2 hover:underline"
                      style={{ color: theme.muted }}
                    >
                      {t.syncChangeRepo}
                    </button>
                    <button
                      type="button"
                      onClick={() => void signOut()}
                      title={t.syncSignOutHint}
                      className="cursor-pointer text-[11px] underline-offset-2 hover:underline"
                      style={{ color: "#DC2626" }}
                    >
                      {t.syncSignOut}
                    </button>
                  </div>
                </>
              )}
            </>
          )}

          {error && (
            <p className="mt-2 text-[11px]" style={{ color: "#DC2626" }}>
              {error}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
