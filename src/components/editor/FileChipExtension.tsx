import { mergeAttributes, Node } from "@tiptap/core";
import {
  NodeViewWrapper,
  ReactNodeViewRenderer,
  type NodeViewProps,
} from "@tiptap/react";
import {
  ExternalLink,
  FileCode2,
  FileImage,
  FileText,
  Folder,
} from "lucide-react";

import { getMessages } from "@/lib/i18n";
import { stashApi } from "@/lib/tauri";

const EXECUTABLE_EXTENSIONS = new Set([
  // Windows executables, scripts & shell types
  "ade",
  "adp",
  "application",
  "appref-ms",
  "appx",
  "bat",
  "chm",
  "cmd",
  "com",
  "cpl",
  "diagcab",
  "exe",
  "gadget",
  "hta",
  "inf",
  "ins",
  "iso",
  "isp",
  "jar",
  "js",
  "jse",
  "library-ms",
  "lnk",
  "msc",
  "msh",
  "msh1",
  "msh2",
  "mshxml",
  "msi",
  "msix",
  "msp",
  "mst",
  "pif",
  "ps1",
  "ps1xml",
  "ps2",
  "psc1",
  "psd1",
  "psm1",
  "py",
  "pyw",
  "reg",
  "scf",
  "scr",
  "searchconnector-ms",
  "settingcontent-ms",
  "shb",
  "shs",
  "url",
  "vb",
  "vbe",
  "vbs",
  "vhd",
  "vhdx",
  "vxd",
  "wsc",
  "wsf",
  "wsh",
  // macOS executables, app bundles, installers, disk images & scripts
  "app",
  "command",
  "sh",
  "zsh",
  "bash",
  "csh",
  "tcsh",
  "ksh",
  "fish",
  "pkg",
  "mpkg",
  "dmg",
  "sparseimage",
  "sparsebundle",
  "cdr",
  "img",
  "scpt",
  "scptd",
  "applescript",
  "workflow",
  "action",
  "prefpane",
  "saver",
  "service",
  "terminal",
  "tool",
  "webloc",
  "inetloc",
  "fileloc",
  "mobileconfig",
  "dylib",
]);

/** macOS directory-backed executable bundles that LaunchServices executes on open. */
const BUNDLE_EXECUTABLE_EXTENSIONS = new Set([
  "app",
  "scptd",
  "workflow",
  "action",
  "pkg",
  "mpkg",
  "prefpane",
  "saver",
  "service",
  "sparsebundle",
]);

/**
 * Always derive the displayed basename from the actual target path
 * so a spoofed `name` attribute can never disguise an executable or network path.
 */
export function deriveDisplayNameFromPath(rawPath: string): string {
  const cleaned = rawPath.trim().replace(/[\\/]+$/, "");
  if (!cleaned) return "Dosya";
  const segments = cleaned.split(/[\\/]/);
  return segments[segments.length - 1] || cleaned;
}

function hasDangerousExtension(name: string, isDir: boolean): boolean {
  const cleaned = name.replace(/[. ]+$/, "");
  const dotIdx = cleaned.lastIndexOf(".");
  if (dotIdx < 0) return false;
  const ext = cleaned.slice(dotIdx + 1).toLowerCase();
  return isDir
    ? BUNDLE_EXECUTABLE_EXTENSIONS.has(ext)
    : EXECUTABLE_EXTENSIONS.has(ext);
}

export function isExecutablePath(path: string, isDir = false): boolean {
  const trimmed = path.trim();
  const base = deriveDisplayNameFromPath(trimmed);
  if (hasDangerousExtension(base, isDir)) return true;
  // Strip NTFS alternate data stream suffixes (e.g. `payload.exe::$DATA`) only when
  // the path is not POSIX-absolute (`/...`) so paths like `/tmp/a\b:evil.sh` never
  // get truncated while relative Windows ADS (`payload.exe::$DATA`) are still caught.
  if (!trimmed.startsWith("/") && base.includes(":")) {
    const withoutAds = base.split(":")[0] ?? base;
    if (hasDangerousExtension(withoutAds, isDir)) return true;
  }
  return false;
}

function getFileIcon(name: string, isDir: boolean) {
  if (isDir) return Folder;
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (
    [
      "png",
      "jpg",
      "jpeg",
      "gif",
      "webp",
      "svg",
      "ico",
      "tiff",
      "tif",
      "heic",
      "heif",
    ].includes(ext)
  ) {
    return FileImage;
  }
  if (
    [
      "ts",
      "tsx",
      "js",
      "jsx",
      "rs",
      "py",
      "go",
      "json",
      "toml",
      "yaml",
      "yml",
      "html",
      "css",
      "sql",
      "sh",
      "zsh",
      "bash",
      "command",
      "ps1",
    ].includes(ext)
  ) {
    return FileCode2;
  }
  return FileText;
}

function FileChipView({ node }: NodeViewProps) {
  const path = String(node.attrs.path ?? "");
  const displayName = deriveDisplayNameFromPath(path);
  const isDir = Boolean(node.attrs.isDir);
  const Icon = getFileIcon(displayName, isDir);

  const handleOpen = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (!path.trim()) return;
    const confirmOpen = () => {
      const loc = document.documentElement.lang === "en" ? "en" : "tr";
      return window.confirm(getMessages(loc).confirmExecutable(path));
    };
    let allowExecutable = false;
    if (isExecutablePath(path, isDir)) {
      if (!confirmOpen()) return;
      allowExecutable = true;
    }
    void stashApi.openExternalPath(path, allowExecutable).catch((err) => {
      const msg = err instanceof Error ? err.message : String(err ?? "");
      if (
        !allowExecutable &&
        (msg.includes("EXECUTABLE_CONFIRMATION_REQUIRED") ||
          msg.toLowerCase().includes("requires user confirmation"))
      ) {
        if (confirmOpen()) {
          void stashApi.openExternalPath(path, true).catch((retryErr) => {
            console.error("Dosya açılamadı:", retryErr);
          });
        }
        return;
      }
      console.error("Dosya açılamadı:", err);
    });
  };

  return (
    <NodeViewWrapper as="span" className="my-1 mr-1.5 inline-flex align-middle">
      <button
        type="button"
        contentEditable={false}
        onClick={handleOpen}
        title={path}
        className="group inline-flex max-w-full cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[12px] font-medium transition-colors"
        style={{
          backgroundColor: "var(--stash-hover-bg)",
          border: "1px solid var(--stash-border)",
          color: "inherit",
        }}
      >
        <Icon
          size={13}
          className="shrink-0"
          style={{ color: "var(--stash-accent)" }}
        />
        <span className="max-w-[200px] truncate">{displayName}</span>
        <ExternalLink
          size={10}
          className="shrink-0 opacity-0 transition-opacity group-hover:opacity-70"
        />
      </button>
    </NodeViewWrapper>
  );
}

export const FileChipExtension = Node.create({
  name: "fileChip",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      path: { default: "" },
      name: { default: "" },
      isDir: { default: false },
    };
  },

  parseHTML() {
    return [{ tag: 'span[data-type="file-chip"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "span",
      mergeAttributes(HTMLAttributes, { "data-type": "file-chip" }),
    ];
  },

  addNodeView() {
    return ReactNodeViewRenderer(FileChipView);
  },
});
