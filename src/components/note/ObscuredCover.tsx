import { Eye, EyeOff } from "lucide-react";

import { getMessages, type AppLocale } from "@/lib/i18n";
import type { NoteTheme } from "@/lib/themes";

interface ObscuredCoverProps {
  theme: NoteTheme;
  locale?: AppLocale;
  onReveal: () => void;
}

/**
 * Frosted cover over a hidden note's blurred content: a quiet badge saying the note is
 * hidden and a button that shows it for now.
 */
export function ObscuredCover({ theme, locale = "tr", onReveal }: ObscuredCoverProps) {
  const t = getMessages(locale);

  return (
    <div
      data-testid="obscured-cover"
      className="obscure-cover absolute inset-0 z-10 flex flex-col items-center justify-center gap-2.5 rounded-lg select-none"
      style={{
        background: `linear-gradient(180deg, rgba(${theme.surfaceRgb}, 0.2) 0%, rgba(${theme.surfaceRgb}, 0.55) 100%)`,
      }}
      onDoubleClick={onReveal}
    >
      <span
        aria-hidden
        className="flex h-10 w-10 items-center justify-center rounded-full"
        style={{
          backgroundColor: theme.activeBg,
          color: theme.accent,
          boxShadow: `0 0 0 6px rgba(${theme.surfaceRgb}, 0.55), 0 6px 18px rgba(0, 0, 0, ${
            theme.isDark ? 0.35 : 0.1
          })`,
        }}
      >
        <EyeOff size={18} strokeWidth={2.1} />
      </span>
      <span
        className="text-[10.5px] font-semibold uppercase tracking-[0.14em]"
        style={{ color: theme.muted }}
      >
        {t.obscuredPreview}
      </span>
      <button
        type="button"
        onClick={onReveal}
        className="mt-0.5 flex cursor-pointer items-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-semibold transition-[filter,transform] hover:brightness-95 active:scale-[0.97]"
        style={{
          backgroundColor: `rgb(${theme.surfaceRgb})`,
          color: theme.text,
          border: `1px solid ${theme.border}`,
          boxShadow: `0 1px 3px rgba(0, 0, 0, ${theme.isDark ? 0.3 : 0.08})`,
        }}
      >
        <Eye size={14} style={{ color: theme.accent }} />
        {t.revealContent}
      </button>
    </div>
  );
}
