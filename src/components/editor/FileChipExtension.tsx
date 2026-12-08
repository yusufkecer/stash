import { mergeAttributes, Node } from "@tiptap/core";
import { NodeViewWrapper, ReactNodeViewRenderer, type NodeViewProps } from "@tiptap/react";
import {
  FileCode2,
  FileImage,
  FileText,
  Folder,
  ExternalLink,
} from "lucide-react";

import { stashApi } from "@/lib/tauri";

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
  const name = String(node.attrs.name ?? path);
  const isDir = Boolean(node.attrs.isDir);
  const Icon = getFileIcon(name, isDir);

  return (
    <NodeViewWrapper as="span" className="my-1 mr-1.5 inline-flex align-middle">
      <button
        type="button"
        contentEditable={false}
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          void stashApi.openExternalPath(path);
        }}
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
        <span className="max-w-[200px] truncate">{name}</span>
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
