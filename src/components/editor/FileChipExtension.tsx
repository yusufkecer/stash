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

import { stashApi } from "@/lib/tauri";

const EXECUTABLE_EXTENSIONS = new Set([
  "exe",
  "bat",
  "cmd",
  "com",
  "msi",
  "ps1",
  "vbs",
  "vbe",
  "js",
  "jse",
  "wsf",
  "scr",
  "hta",
  "jar",
  "lnk",
  "reg",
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

export function isExecutablePath(path: string): boolean {
  const ext = deriveDisplayNameFromPath(path).split(".").pop()?.toLowerCase() ?? "";
  return EXECUTABLE_EXTENSIONS.has(ext);
}

function getFileIcon(name: string, isDir: boolean) {
  if (isDir) return Folder;
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["png", "jpg", "jpeg", "gif", "webp", "svg", "ico"].includes(ext)) {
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
    if (!isDir && isExecutablePath(path)) {
      const ok = window.confirm(
        `Bu çalıştırılabilir dosyayı açmak istediğinden emin misin?\n\n${path}`
      );
      if (!ok) return;
    }
    void stashApi.openExternalPath(path);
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
