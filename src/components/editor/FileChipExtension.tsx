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
  // macOS executables, app bundles, installers & scripts
  "app",
  "command",
  "sh",
  "zsh",
  "bash",
  "pkg",
  "mpkg",
  "dmg",
  "scpt",
  "scptd",
  "applescript",
  "workflow",
  "action",
  "terminal",
  "tool",
  "webloc",
  "inetloc",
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

export function isExecutablePath(path: string, isDir = false): boolean {
  const trimmed = path.trim();
  const base = deriveDisplayNameFromPath(trimmed);
  // Only strip NTFS alternate data stream suffixes (e.g. `payload.exe::$DATA`) on
  // Windows-style paths so a POSIX/macOS filename containing `:` (e.g. `foo:bar.sh`)
  // cannot bypass extension checks.
  const isWindowsStylePath =
    /^[a-zA-Z]:[\\/]/.test(trimmed) ||
    trimmed.startsWith("\\\\") ||
    trimmed.includes("\\");
  const withoutAds = isWindowsStylePath ? (base.split(":")[0] ?? base) : base;
  const cleaned = withoutAds.replace(/[. ]+$/, "");
  const dotIdx = cleaned.lastIndexOf(".");
  if (dotIdx < 0) return false;
  const ext = cleaned.slice(dotIdx + 1).toLowerCase();
  if (isDir) {
    return BUNDLE_EXECUTABLE_EXTENSIONS.has(ext);
  }
  return EXECUTABLE_EXTENSIONS.has(ext);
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
    let allowExecutable = false;
    if (isExecutablePath(path, isDir)) {
      const loc = document.documentElement.lang === "en" ? "en" : "tr";
      const ok = window.confirm(getMessages(loc).confirmExecutable(path));
      if (!ok) return;
      allowExecutable = true;
    }
    void stashApi.openExternalPath(path, allowExecutable);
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
