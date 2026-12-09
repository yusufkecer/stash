import { Component, type ErrorInfo, type ReactNode } from "react";

import { isSecondaryClick } from "@/lib/platform";
import { stashApi } from "@/lib/tauri";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { hasError: false, message: "" };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    const isEn =
      typeof document !== "undefined" &&
      document.documentElement.lang === "en";
    return {
      hasError: true,
      message:
        error?.message ||
        (isEn
          ? "An unexpected UI error occurred."
          : "Beklenmeyen bir arayüz hatası oluştu."),
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Stash UI error:", error, info.componentStack);
    void stashApi.revealCurrentWindow();
  }

  render() {
    if (this.state.hasError) {
      const isEn =
        typeof document !== "undefined" &&
        document.documentElement.lang === "en";
      return (
        <div className="flex h-full w-full flex-col overflow-hidden rounded-lg border border-white/10 bg-[#1B1D24]/95 text-[#F3F4F6]">
          <div
            onMouseDown={(e) => {
              if (
                isSecondaryClick(e) ||
                (e.target as HTMLElement).closest("button")
              ) {
                return;
              }
              void stashApi.startWindowDragging();
            }}
            className="flex h-9 shrink-0 items-center justify-between border-b border-white/10 px-3 text-xs select-none"
          >
            <span className="font-semibold">Stash</span>
            <button
              type="button"
              onClick={() => void stashApi.closeCurrentWindow()}
              className="cursor-pointer rounded px-2 py-0.5 text-white/70 hover:bg-white/10 hover:text-white"
            >
              ✕
            </button>
          </div>
          <div className="flex flex-1 flex-col items-center justify-center gap-3 p-5 text-center">
            <p className="text-sm font-semibold">
              {isEn
                ? "Something went wrong loading this window"
                : "Pencere yüklenirken bir hata oluştu"}
            </p>
            <p className="max-w-xs text-xs text-white/60">
              {this.state.message}
            </p>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => window.location.reload()}
                className="cursor-pointer rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-medium text-white hover:opacity-90"
              >
                {isEn ? "Reload" : "Yeniden Yükle"}
              </button>
              <button
                type="button"
                onClick={() => void stashApi.closeCurrentWindow()}
                className="cursor-pointer rounded-lg border border-white/15 px-3 py-1.5 text-xs font-medium text-white/80 hover:bg-white/10"
              >
                {isEn ? "Close" : "Kapat"}
              </button>
            </div>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}
