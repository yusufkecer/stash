import { useEffect, useRef } from "react";
import { EditorContent, useEditor, useEditorState, type Editor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
import Image from "@tiptap/extension-image";
import Link from "@tiptap/extension-link";
import Placeholder from "@tiptap/extension-placeholder";
import TaskItem from "@tiptap/extension-task-item";
import TaskList from "@tiptap/extension-task-list";
import { lowlight } from "./lowlight";
import {
  Bold,
  CheckSquare,
  Code,
  FileCode,
  Italic,
  List,
  Strikethrough,
} from "lucide-react";

import { stashApi } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";
import { FileChipExtension } from "./FileChipExtension";
import { blobToDataUrl, isImageFilename, looksLikeCode } from "./smartPaste";

/** Strips any file-chip spans from clipboard HTML so pasted web content cannot spoof local file shortcuts. */
export function sanitizePastedHtml(html: string): string {
  if (!html.includes("file-chip")) return html;
  try {
    const parser = new DOMParser();
    const doc = parser.parseFromString(html, "text/html");
    doc.querySelectorAll('span[data-type="file-chip"]').forEach((el) => {
      el.remove();
    });
    return doc.body.innerHTML;
  } catch {
    return html.replace(/<span[^>]*data-type=["']file-chip["'][^>]*>[\s\S]*?<\/span>/gi, "");
  }
}

interface NoteEditorProps {
  tabId: string;
  initialContent: string;
  theme: NoteTheme;
  fontScale: number;
  isLocked: boolean;
  showFormatBar: boolean;
  onChange: (html: string, plainText: string) => void;
}

export function NoteEditor({
  tabId,
  initialContent,
  theme,
  fontScale,
  isLocked,
  showFormatBar,
  onChange,
}: NoteEditorProps) {
  const activeTabIdRef = useRef(tabId);
  const suppressEmitRef = useRef(false);
  const editorRef = useRef<Editor | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        codeBlock: false,
        link: false,
      }),
      CodeBlockLowlight.configure({
        lowlight,
      }),
      TaskList,
      TaskItem.configure({
        nested: true,
      }),
      Link.configure({
        openOnClick: false,
        autolink: true,
        linkOnPaste: true,
        HTMLAttributes: {
          rel: "noopener noreferrer nofollow",
        },
      }),
      Image.configure({
        allowBase64: true,
      }),
      Placeholder.configure({
        placeholder: "Notunu yaz, ekran görüntüsü yapıştır veya dosya sürükle...",
      }),
      FileChipExtension,
    ],
    content: initialContent,
    editable: !isLocked,
    editorProps: {
      attributes: {
        class: "stash-editor",
        spellcheck: "false",
        "data-dark": theme.isDark ? "true" : "false",
      },
      transformPastedHTML(html) {
        return sanitizePastedHtml(html);
      },
      handleClick(_view, _pos, event) {
        const anchor = (event.target as HTMLElement | null)?.closest("a");
        if (anchor && anchor.href) {
          event.preventDefault();
          void stashApi.openExternalUrl(anchor.href);
          return true;
        }
        return false;
      },
      handlePaste(view, event) {
        if (!view.editable) return false;
        const clipboard = event.clipboardData;
        if (!clipboard) return false;

        // 1. Smart Paste: Images & Screenshots
        const items = Array.from(clipboard.items);
        const imageItem = items.find((item) => item.type.startsWith("image/"));
        if (imageItem) {
          const file = imageItem.getAsFile();
          if (file) {
            event.preventDefault();
            void (async () => {
              try {
                const dataUrl = await blobToDataUrl(file);
                const assetSrc = await stashApi.savePastedImage(
                  dataUrl,
                  file.type || "image/png"
                );
                editorRef.current?.chain().focus().setImage({ src: assetSrc }).run();
              } catch (err) {
                console.error("Görsel yapıştırılamadı:", err);
              }
            })();
            return true;
          }
        }

        // 2. Smart Paste: Multi-line Code Detection (only when pasting plain text outside codeBlock)
        const html = clipboard.getData("text/html");
        const text = clipboard.getData("text/plain");
        if (!html && text && looksLikeCode(text)) {
          const isInCode = view.state.selection.$from.parent.type.name === "codeBlock";
          if (!isInCode) {
            event.preventDefault();
            editorRef.current
              ?.chain()
              .focus()
              .insertContent({
                type: "codeBlock",
                content: [{ type: "text", text: text.replace(/\r\n/g, "\n") }],
              })
              .run();
            return true;
          }
        }

        return false;
      },
    },
    onUpdate({ editor: ed }) {
      if (suppressEmitRef.current) return;
      onChangeRef.current(ed.getHTML(), ed.getText({ blockSeparator: "\n" }));
    },
  });

  editorRef.current = editor;

  // Sync editable state when lock toggles
  useEffect(() => {
    if (!editor) return;
    editor.setEditable(!isLocked);
  }, [editor, isLocked]);

  // Keep dark attribute in sync for syntax highlighting colors
  useEffect(() => {
    if (!editor) return;
    editor.view.dom.setAttribute("data-dark", theme.isDark ? "true" : "false");
  }, [editor, theme.isDark]);

  // Swap editor document cleanly when switching tabs
  useEffect(() => {
    if (!editor) return;
    if (activeTabIdRef.current !== tabId) {
      activeTabIdRef.current = tabId;
      suppressEmitRef.current = true;
      editor.commands.setContent(initialContent || "", { emitUpdate: false });
      suppressEmitRef.current = false;
    }
  }, [editor, tabId, initialContent]);

  // Native Tauri drag-drop files & folders -> inline FileChip or Image
  useEffect(() => {
    if (!editor) return;
    let unlisten: (() => void) | undefined;

    stashApi.onFilesDropped((droppedItems) => {
      if (!editor.isEditable || droppedItems.length === 0) return;
      void (async () => {
        for (const item of droppedItems) {
          if (!item.is_dir && isImageFilename(item.name)) {
            try {
              const assetSrc = await stashApi.copyDroppedImage(item.path);
              editorRef.current?.chain().focus().setImage({ src: assetSrc }).run();
            } catch (err) {
              console.error("Bırakılan görsel kopyalanamadı:", err);
            }
          } else {
            editorRef.current
              ?.chain()
              .focus()
              .insertContent([
                {
                  type: "fileChip",
                  attrs: {
                    path: item.path,
                    name: item.name,
                    isDir: item.is_dir,
                  },
                },
                { type: "text", text: " " },
              ])
              .run();
          }
        }
      })();
    }).then((fn) => {
      unlisten = fn;
    });

    return () => unlisten?.();
  }, [editor]);

  const editorState = useEditorState({
    editor,
    selector: (ctx) => {
      const ed = ctx.editor;
      if (!ed) {
        return {
          taskList: false,
          bulletList: false,
          codeBlock: false,
          bold: false,
          italic: false,
          strike: false,
          code: false,
        };
      }
      return {
        taskList: ed.isActive("taskList"),
        bulletList: ed.isActive("bulletList"),
        codeBlock: ed.isActive("codeBlock"),
        bold: ed.isActive("bold"),
        italic: ed.isActive("italic"),
        strike: ed.isActive("strike"),
        code: ed.isActive("code"),
      };
    },
  });

  const formatActions = [
    {
      label: "Kontrol Listesi",
      icon: CheckSquare,
      active: editorState?.taskList ?? false,
      run: () => editor?.chain().focus().toggleTaskList().run(),
    },
    {
      label: "Madde İşareti",
      icon: List,
      active: editorState?.bulletList ?? false,
      run: () => editor?.chain().focus().toggleBulletList().run(),
    },
    {
      label: "Kod Bloğu",
      icon: FileCode,
      active: editorState?.codeBlock ?? false,
      run: () => editor?.chain().focus().toggleCodeBlock().run(),
    },
    {
      label: "Kalın (Ctrl+B)",
      icon: Bold,
      active: editorState?.bold ?? false,
      run: () => {
        if (!editor) return;
        const chain = editor.chain().focus();
        if (editor.isActive("code")) chain.unsetCode();
        chain.toggleBold().run();
      },
    },
    {
      label: "İtalik (Ctrl+I)",
      icon: Italic,
      active: editorState?.italic ?? false,
      run: () => {
        if (!editor) return;
        const chain = editor.chain().focus();
        if (editor.isActive("code")) chain.unsetCode();
        chain.toggleItalic().run();
      },
    },
    {
      label: "Üstü Çizili",
      icon: Strikethrough,
      active: editorState?.strike ?? false,
      run: () => {
        if (!editor) return;
        const chain = editor.chain().focus();
        if (editor.isActive("code")) chain.unsetCode();
        chain.toggleStrike().run();
      },
    },
    {
      label: "Satır İçi Kod",
      icon: Code,
      active: editorState?.code ?? false,
      run: () => {
        if (!editor) return;
        const chain = editor.chain().focus();
        if (!editor.isActive("code")) {
          chain.unsetBold().unsetItalic().unsetStrike();
        }
        chain.toggleCode().run();
      },
    },
  ];

  return (
    <div
      className="flex min-h-0 flex-1 flex-col"
      style={
        {
          "--stash-accent": theme.accent,
          "--stash-muted": theme.muted,
          "--stash-border": theme.border,
          "--stash-hover-bg": theme.hoverBg,
          "--stash-code-bg": theme.isDark
            ? "rgba(0, 0, 0, 0.28)"
            : "rgba(15, 23, 42, 0.045)",
        } as React.CSSProperties
      }
    >
      <div
        className="stash-scroll min-h-0 flex-1 overflow-y-auto pr-0.5"
        style={{
          fontSize: `${Math.round(13.5 * fontScale)}px`,
          cursor: isLocked ? "default" : "text",
        }}
      >
        <EditorContent editor={editor} className="h-full" />
      </div>

      {/* Whisper-quiet bottom formatting strip (only on hover & unlocked) */}
      {!isLocked && (
        <div
          className="mt-1.5 flex shrink-0 items-center gap-0.5 border-t pt-1.5 transition-opacity duration-150 select-none"
          style={{
            borderColor: showFormatBar ? theme.border : "transparent",
            opacity: showFormatBar ? 1 : 0,
            pointerEvents: showFormatBar ? "auto" : "none",
          }}
        >
          {formatActions.map(({ label, icon: Icon, active, run }) => (
            <button
              key={label}
              type="button"
              title={label}
              aria-pressed={active}
              onMouseDown={(e) => {
                // Keep editor focus intact when clicking formatting buttons
                e.preventDefault();
                run();
              }}
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={{
                color: active ? theme.accent : theme.muted,
                backgroundColor: active ? theme.activeBg : "transparent",
              }}
            >
              <Icon size={13} />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
