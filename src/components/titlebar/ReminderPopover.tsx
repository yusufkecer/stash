import { useEffect, useRef, useState } from "react";
import { BellOff, Clock } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";

interface ReminderPopoverProps {
  theme: NoteTheme;
  locale?: AppLocale;
  reminderAt: string | null;
  /** At a screen edge the note has no title bar: sit right under the header chips. */
  docked?: boolean;
  onSetReminder: (iso: string | null) => void;
  onClose: () => void;
}

function toLocalDatetimeInputValue(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate()
  )}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function ReminderPopover({
  theme,
  locale = "tr",
  reminderAt,
  docked = false,
  onSetReminder,
  onClose,
}: ReminderPopoverProps) {
  const t = getMessages(locale);
  const ref = useRef<HTMLDivElement>(null);
  const [customValue, setCustomValue] = useState(() => {
    const initial = reminderAt
      ? new Date(reminderAt)
      : new Date(Date.now() + 60 * 60 * 1000);
    return toLocalDatetimeInputValue(initial);
  });

  useEffect(() => {
    const onMouseDown = (e: MouseEvent) => {
      // The button that toggles this popover closes it itself (closing here first
      // would make that click open it right again)
      if ((e.target as HTMLElement | null)?.closest?.("[data-popover-toggle]")) return;
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose]);

  const applyPresetMinutes = (minutes: number) => {
    onSetReminder(new Date(Date.now() + minutes * 60 * 1000).toISOString());
    onClose();
  };

  const applyTomorrowMorning = () => {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    d.setHours(9, 0, 0, 0);
    onSetReminder(d.toISOString());
    onClose();
  };

  const applyCustom = () => {
    if (!customValue) return;
    const parsed = new Date(customValue);
    if (!Number.isNaN(parsed.getTime())) {
      onSetReminder(parsed.toISOString());
      onClose();
    }
  };

  return (
    <div
      ref={ref}
      className={`absolute right-2.5 z-50 w-64 min-w-[15rem] max-w-[calc(100%-1.25rem)] rounded-xl p-3 shadow-xl select-none ${
        docked ? "top-2" : "top-10"
      }`}
      style={{
        backgroundColor: theme.popoverBg,
        border: `1px solid ${theme.border}`,
        color: theme.text,
        boxShadow: theme.isDark
          ? "0 14px 32px rgba(0, 0, 0, 0.45)"
          : "0 12px 28px rgba(15, 23, 42, 0.14)",
      }}
    >
      <div
        className="mb-2 flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wide"
        style={{ color: theme.muted }}
      >
        <Clock size={12} />
        {t.reminderTitle}
      </div>

      <div className="mb-2.5 grid grid-cols-2 gap-1.5 text-xs">
        <button
          type="button"
          onClick={() => applyPresetMinutes(15)}
          className="cursor-pointer rounded-lg py-1.5 font-medium transition-colors"
          style={{ backgroundColor: theme.hoverBg }}
        >
          {t.in15Min}
        </button>
        <button
          type="button"
          onClick={() => applyPresetMinutes(60)}
          className="cursor-pointer rounded-lg py-1.5 font-medium transition-colors"
          style={{ backgroundColor: theme.hoverBg }}
        >
          {t.in1Hour}
        </button>
        <button
          type="button"
          onClick={() => applyPresetMinutes(180)}
          className="cursor-pointer rounded-lg py-1.5 font-medium transition-colors"
          style={{ backgroundColor: theme.hoverBg }}
        >
          {locale === "en" ? "In 3 hours" : "3 saat sonra"}
        </button>
        <button
          type="button"
          onClick={applyTomorrowMorning}
          className="cursor-pointer rounded-lg py-1.5 font-medium transition-colors"
          style={{ backgroundColor: theme.hoverBg }}
        >
          {t.tomorrow9}
        </button>
      </div>

      <div className="border-t pt-2.5" style={{ borderColor: theme.border }}>
        <input
          type="datetime-local"
          value={customValue}
          onChange={(e) => setCustomValue(e.target.value)}
          className="mb-2 w-full rounded-lg px-2 py-1.5 text-[11px] outline-none"
          style={{
            backgroundColor: theme.hoverBg,
            border: `1px solid ${theme.border}`,
            color: theme.text,
            colorScheme: theme.isDark ? "dark" : "light",
          }}
        />
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={applyCustom}
            className="flex-1 cursor-pointer rounded-lg py-1.5 text-xs font-semibold text-white transition-opacity hover:opacity-90"
            style={{ backgroundColor: theme.accent }}
          >
            {t.save}
          </button>
          {reminderAt && (
            <button
              type="button"
              onClick={() => {
                onSetReminder(null);
                onClose();
              }}
              title={t.clearReminder}
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-red-500 transition-colors hover:bg-red-500/15"
            >
              <BellOff size={13} />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
