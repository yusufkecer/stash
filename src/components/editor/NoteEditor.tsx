import { useCallback, useEffect, useRef, useState } from "react";
import { Extension } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import {
  EditorContent,
  useEditor,
  useEditorState,
  type Editor,
} from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
import Highlight from "@tiptap/extension-highlight";
import Image from "@tiptap/extension-image";
import Link from "@tiptap/extension-link";
import Placeholder from "@tiptap/extension-placeholder";
import TaskItem from "@tiptap/extension-task-item";
import TaskList from "@tiptap/extension-task-list";
import { Color, TextStyle } from "@tiptap/extension-text-style";
import { lowlight } from "./lowlight";
import {
  Baseline,
  Bold,
  Check,
  CheckCheck,
  CheckSquare,
  ChevronDown,
  ChevronUp,
  Code,
  Copy,
  Eraser,
  FileCode,
  Hash,
  Heading2,
  Highlighter,
  Italic,
  List,
  RotateCcw,
  Search,
  Strikethrough,
  Trash2,
  X,
} from "lucide-react";

import { foldForMatch, getMessages, type AppLocale } from "@/lib/i18n";
import { isSecondaryClick } from "@/lib/platform";
import { stashApi } from "@/lib/tauri";
import type { NoteTheme } from "@/lib/themes";
import { FileChipExtension } from "./FileChipExtension";
import { blobToDataUrl, isImageFilename, looksLikeCode } from "./smartPaste";

const TEXT_COLORS_LIGHT = [
  { label: { tr: "Kırmızı", en: "Red" }, hex: "#DC2626" },
  { label: { tr: "Turuncu", en: "Orange" }, hex: "#EA580C" },
  { label: { tr: "Kehribar", en: "Amber" }, hex: "#B45309" },
  { label: { tr: "Yeşil", en: "Green" }, hex: "#15803D" },
  { label: { tr: "Mavi", en: "Blue" }, hex: "#2563EB" },
  { label: { tr: "Mor", en: "Purple" }, hex: "#7C3AED" },
  { label: { tr: "Pembe", en: "Pink" }, hex: "#DB2777" },
];

const TEXT_COLORS_DARK = [
  { label: { tr: "Kırmızı", en: "Red" }, hex: "#F87171" },
  { label: { tr: "Turuncu", en: "Orange" }, hex: "#FB923C" },
  { label: { tr: "Sarı", en: "Yellow" }, hex: "#FACC15" },
  { label: { tr: "Yeşil", en: "Green" }, hex: "#4ADE80" },
  { label: { tr: "Mavi", en: "Blue" }, hex: "#60A5FA" },
  { label: { tr: "Mor", en: "Purple" }, hex: "#A78BFA" },
  { label: { tr: "Pembe", en: "Pink" }, hex: "#F472B6" },
];

const HIGHLIGHT_COLORS_LIGHT = [
  { label: { tr: "Sarı Vurgu", en: "Yellow Highlight" }, hex: "rgba(250, 204, 21, 0.38)" },
  { label: { tr: "Yeşil Vurgu", en: "Green Highlight" }, hex: "rgba(74, 222, 128, 0.34)" },
  { label: { tr: "Mavi Vurgu", en: "Blue Highlight" }, hex: "rgba(96, 165, 250, 0.32)" },
  { label: { tr: "Mor Vurgu", en: "Purple Highlight" }, hex: "rgba(167, 139, 250, 0.32)" },
  { label: { tr: "Pembe Vurgu", en: "Pink Highlight" }, hex: "rgba(244, 114, 182, 0.32)" },
];

const HIGHLIGHT_COLORS_DARK = [
  { label: { tr: "Sarı Vurgu", en: "Yellow Highlight" }, hex: "rgba(250, 204, 21, 0.28)" },
  { label: { tr: "Yeşil Vurgu", en: "Green Highlight" }, hex: "rgba(74, 222, 128, 0.25)" },
  { label: { tr: "Mavi Vurgu", en: "Blue Highlight" }, hex: "rgba(96, 165, 250, 0.28)" },
  { label: { tr: "Mor Vurgu", en: "Purple Highlight" }, hex: "rgba(167, 139, 250, 0.28)" },
  { label: { tr: "Pembe Vurgu", en: "Pink Highlight" }, hex: "rgba(244, 114, 182, 0.28)" },
];

/**
 * Strips any file-chip spans from clipboard HTML so pasted web content cannot spoof local file shortcuts.
 * Always parses via DOMParser so HTML entity encodings like `data-type="file&#45;chip"` cannot bypass it.
 */
export function sanitizePastedHtml(html: string): string {
  if (!html) return html;
  try {
    const parser = new DOMParser();
    const doc = parser.parseFromString(html, "text/html");
    const chips = doc.querySelectorAll('[data-type="file-chip"]');
    if (chips.length === 0) return html;
    chips.forEach((el) => {
      el.remove();
    });
    return doc.body.innerHTML;
  } catch {
    return html.replace(
      /<[^>]*data-type=["'][^"']*file[^"']*chip[^"']*["'][^>]*>[\s\S]*?<\/[^>]+>/gi,
      ""
    );
  }
}

interface TextMatchRange {
  from: number;
  to: number;
}

interface SearchHighlightState {
  ranges: TextMatchRange[];
  activeIndex: number;
}

const searchHighlightKey = new PluginKey<SearchHighlightState>(
  "stashSearchHighlight"
);

const SearchHighlightExtension = Extension.create({
  name: "searchHighlight",
  addProseMirrorPlugins() {
    return [
      new Plugin<SearchHighlightState>({
        key: searchHighlightKey,
        state: {
          init: () => ({ ranges: [], activeIndex: 0 }),
          apply(tr, prev) {
            const next = tr.getMeta(searchHighlightKey) as
              | SearchHighlightState
              | undefined;
            if (next) return next;
            if (tr.docChanged) {
              return { ranges: [], activeIndex: 0 };
            }
            return prev;
          },
        },
        props: {
          decorations(state) {
            const pluginState = searchHighlightKey.getState(state);
            if (!pluginState || pluginState.ranges.length === 0) {
              return DecorationSet.empty;
            }
            const docSize = state.doc.content.size;
            const decos: Decoration[] = [];
            pluginState.ranges.forEach((r, idx) => {
              if (r.from >= 0 && r.to <= docSize && r.from < r.to) {
                decos.push(
                  Decoration.inline(r.from, r.to, {
                    class:
                      idx === pluginState.activeIndex
                        ? "stash-search-active"
                        : "stash-search-match",
                  })
                );
              }
            });
            return DecorationSet.create(state.doc, decos);
          },
        },
      }),
    ];
  },
});

/**
 * Finds all case-insensitive matches across inline marks (bold/italic/code) by
 * flattening each textblock into a parallel character -> document-position map.
 */
function findEditorMatches(editor: Editor, rawQuery: string): TextMatchRange[] {
  const q = foldForMatch(rawQuery.trim());
  if (!q) return [];
  const matches: TextMatchRange[] = [];

  editor.state.doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    const chars: string[] = [];
    const positions: number[] = [];

    node.descendants((child, childOffset) => {
      if (child.isText && child.text) {
        const basePos = pos + 1 + childOffset;
        for (let i = 0; i < child.text.length; i++) {
          const folded = foldForMatch(child.text[i]);
          for (let j = 0; j < folded.length; j++) {
            chars.push(folded[j]);
            positions.push(basePos + i);
          }
        }
      }
      return true;
    });

    if (chars.length === 0) return false;
    const blockLower = chars.join("");
    let startIdx = 0;
    while (startIdx < blockLower.length) {
      const idx = blockLower.indexOf(q, startIdx);
      if (idx === -1) break;
      const from = positions[idx];
      const to = positions[idx + q.length - 1] + 1;
      if (from < to) {
        matches.push({ from, to });
      }
      startIdx = idx + Math.max(1, q.length);
    }
    return false;
  });

  return matches;
}

function hasUncheckedDescendantTask(
  node: Parameters<Parameters<Editor["state"]["doc"]["descendants"]>[0]>[0]
): boolean {
  let found = false;
  node.descendants((child) => {
    if (child.type.name === "taskItem" && !child.attrs.checked) {
      found = true;
      return false;
    }
    return !found;
  });
  return found;
}

interface NoteEditorProps {
  tabId: string;
  locale?: AppLocale;
  externalRevision?: number;
  noteTitle?: string;
  initialContent: string;
  theme: NoteTheme;
  fontScale: number;
  isLocked: boolean;
  showFormatBar: boolean;
  isTitleFocused?: boolean;
  titleColor?: string | null;
  hasTags?: boolean;
  completedTasksCount?: number;
  isSearchOpen?: boolean;
  onCloseSearch?: () => void;
  onChangeTitleColor?: (hex: string | null) => void;
  onToggleAddTag?: () => void;
  onTrashNote?: () => void;
  onChange: (html: string, plainText: string) => void;
}

export function NoteEditor({
  tabId,
  locale = "tr",
  externalRevision = 0,
  noteTitle = "",
  initialContent,
  theme,
  fontScale,
  isLocked,
  showFormatBar,
  isTitleFocused = false,
  titleColor = null,
  hasTags = false,
  completedTasksCount = 0,
  isSearchOpen = false,
  onCloseSearch,
  onChangeTitleColor,
  onToggleAddTag,
  onTrashNote,
  onChange,
}: NoteEditorProps) {
  const t = getMessages(locale);
  const localeRef = useRef(locale);
  localeRef.current = locale;
  const activeTabIdRef = useRef(tabId);
  const lastExternalRevRef = useRef(externalRevision);
  const suppressEmitRef = useRef(false);
  const editorRef = useRef<Editor | null>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const copyTimerRef = useRef<number | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  const [openPicker, setOpenPicker] = useState<
    "color" | "highlight" | "clear" | null
  >(null);
  const [copied, setCopied] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [matchRanges, setMatchRanges] = useState<TextMatchRange[]>([]);
  const [activeMatchIdx, setActiveMatchIdx] = useState(0);
  const activeMatchIdxRef = useRef(0);
  activeMatchIdxRef.current = activeMatchIdx;

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        codeBlock: false,
        link: false,
      }),
      TextStyle,
      Color,
      Highlight.configure({
        multicolor: true,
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
        placeholder: () => getMessages(localeRef.current).editorPlaceholder,
      }),
      FileChipExtension,
      SearchHighlightExtension,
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
                editorRef.current
                  ?.chain()
                  .focus()
                  .setImage({ src: assetSrc })
                  .run();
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
          const isInCode =
            view.state.selection.$from.parent.type.name === "codeBlock";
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

  // Close color/highlight picker on outside click or Escape
  useEffect(() => {
    if (!openPicker) return;
    const onMouseDown = (e: MouseEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(e.target as Node)) {
        setOpenPicker(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpenPicker(null);
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openPicker]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  // Sync editable state when lock toggles
  useEffect(() => {
    if (!editor) return;
    editor.setEditable(!isLocked);
    if (isLocked) setOpenPicker(null);
  }, [editor, isLocked]);

  // Keep dark attribute in sync for syntax highlighting colors
  useEffect(() => {
    if (!editor) return;
    editor.view.dom.setAttribute("data-dark", theme.isDark ? "true" : "false");
  }, [editor, theme.isDark]);

  // Swap editor document cleanly when switching tabs or when a newer server/imported revision arrives
  useEffect(() => {
    if (!editor) return;
    const tabChanged = activeTabIdRef.current !== tabId;
    const revisionChanged = lastExternalRevRef.current !== externalRevision;
    if (tabChanged || revisionChanged) {
      activeTabIdRef.current = tabId;
      lastExternalRevRef.current = externalRevision;
      const targetHtml = initialContent || "";
      if (tabChanged || editor.getHTML() !== targetHtml) {
        suppressEmitRef.current = true;
        editor.commands.setContent(targetHtml, { emitUpdate: false });
        suppressEmitRef.current = false;
      }
    }
  }, [editor, tabId, externalRevision, initialContent]);

  const applySearchDecorations = useCallback(
    (ed: Editor, ranges: TextMatchRange[], activeIndex: number) => {
      const tr = ed.state.tr.setMeta(searchHighlightKey, {
        ranges,
        activeIndex,
      });
      ed.view.dispatch(tr);
    },
    []
  );

  // Focus & recompute in-note search matches when Ctrl+F opens, query changes, or doc updates
  useEffect(() => {
    if (isSearchOpen) {
      requestAnimationFrame(() => {
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      });
    } else {
      setSearchQuery("");
      setMatchRanges([]);
      setActiveMatchIdx(0);
      if (editor) {
        applySearchDecorations(editor, [], 0);
      }
    }
  }, [isSearchOpen, editor, applySearchDecorations]);

  useEffect(() => {
    if (!editor || !isSearchOpen) return;

    const recompute = (preserveIndex: boolean) => {
      const found = findEditorMatches(editor, searchQuery);
      const nextIdx =
        found.length === 0
          ? 0
          : preserveIndex
            ? Math.min(activeMatchIdxRef.current, found.length - 1)
            : 0;
      activeMatchIdxRef.current = nextIdx;
      setMatchRanges(found);
      setActiveMatchIdx(nextIdx);
      applySearchDecorations(editor, found, nextIdx);
      if (found.length > 0 && !preserveIndex) {
        editor.commands.setTextSelection(found[nextIdx]);
        editor.commands.scrollIntoView();
      }
    };

    recompute(false);
    const onDocUpdate = () => recompute(true);
    editor.on("update", onDocUpdate);
    return () => {
      editor.off("update", onDocUpdate);
    };
  }, [editor, isSearchOpen, searchQuery, tabId, externalRevision, applySearchDecorations]);

  // Repaint TipTap placeholder decoration immediately on live TR <-> EN locale switch
  useEffect(() => {
    if (!editor) return;
    editor.view.dispatch(editor.state.tr);
  }, [editor, locale]);

  const jumpToMatch = (delta: number) => {
    if (!editor || matchRanges.length === 0) return;
    const nextIdx =
      (activeMatchIdx + delta + matchRanges.length) % matchRanges.length;
    setActiveMatchIdx(nextIdx);
    applySearchDecorations(editor, matchRanges, nextIdx);
    const range = matchRanges[nextIdx];
    editor.chain().setTextSelection(range).scrollIntoView().run();
  };

  // Native Tauri drag-drop files & folders -> copy images to $DATA/Stash/attachments or insert FileChip
  useEffect(() => {
    if (!editor) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    stashApi
      .onFilesDropped((droppedItems) => {
        if (!editor.isEditable || droppedItems.length === 0) return;
        void (async () => {
          for (const item of droppedItems) {
            if (!item.is_dir && isImageFilename(item.name)) {
              try {
                const assetSrc = await stashApi.copyDroppedImage(item.path);
                editorRef.current
                  ?.chain()
                  .focus()
                  .setImage({ src: assetSrc })
                  .run();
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
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [editor]);

  const editorState = useEditorState({
    editor,
    selector: (ctx) => {
      const ed = ctx.editor;
      if (!ed) {
        return {
          heading: false,
          taskList: false,
          bulletList: false,
          codeBlock: false,
          bold: false,
          italic: false,
          strike: false,
          code: false,
          textColor: null as string | null,
          highlightColor: null as string | null,
        };
      }
      return {
        heading: ed.isActive("heading"),
        taskList: ed.isActive("taskList"),
        bulletList: ed.isActive("bulletList"),
        codeBlock: ed.isActive("codeBlock"),
        bold: ed.isActive("bold"),
        italic: ed.isActive("italic"),
        strike: ed.isActive("strike"),
        code: ed.isActive("code"),
        textColor:
          (ed.getAttributes("textStyle").color as string | undefined) ?? null,
        highlightColor:
          (ed.getAttributes("highlight").color as string | undefined) ?? null,
      };
    },
  });

  const formatActions = [
    {
      label: t.headingH2,
      icon: Heading2,
      active: editorState?.heading ?? false,
      run: () => editor?.chain().focus().toggleHeading({ level: 2 }).run(),
    },
    {
      label: t.checklist,
      icon: CheckSquare,
      active: editorState?.taskList ?? false,
      run: () => editor?.chain().focus().toggleTaskList().run(),
    },
    {
      label: t.bulletList,
      icon: List,
      active: editorState?.bulletList ?? false,
      run: () => editor?.chain().focus().toggleBulletList().run(),
    },
    {
      label: t.codeBlock,
      icon: FileCode,
      active: editorState?.codeBlock ?? false,
      run: () => editor?.chain().focus().toggleCodeBlock().run(),
    },
    {
      label: t.bold,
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
      label: t.italic,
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
      label: t.strike,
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
      label: t.inlineCode,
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

  const textPalette = theme.isDark ? TEXT_COLORS_DARK : TEXT_COLORS_LIGHT;
  const highlightPalette = theme.isDark
    ? HIGHLIGHT_COLORS_DARK
    : HIGHLIGHT_COLORS_LIGHT;

  const activeTextColor = isTitleFocused
    ? titleColor
    : (editorState?.textColor ?? null);
  const activeHighlight = editorState?.highlightColor ?? null;
  const barVisible = showFormatBar || openPicker !== null || isTitleFocused;

  const applyTextColor = (hex: string | null) => {
    if (isTitleFocused && onChangeTitleColor) {
      onChangeTitleColor(hex);
      setOpenPicker(null);
      return;
    }
    if (!editor) return;
    const chain = editor.chain().focus();
    if (editor.isActive("code")) chain.unsetCode();
    if (hex) {
      chain.setColor(hex).run();
    } else {
      chain.unsetColor().run();
    }
    setOpenPicker(null);
  };

  const applyHighlight = (hex: string | null) => {
    if (!editor) return;
    if (hex) {
      editor.chain().focus().setHighlight({ color: hex }).run();
    } else {
      editor.chain().focus().unsetHighlight().run();
    }
    setOpenPicker(null);
  };

  const handleCopyContent = async () => {
    const bodyText = editor?.getText({ blockSeparator: "\n" }).trim() ?? "";
    const trimmedTitle = noteTitle.trim();
    const payload =
      trimmedTitle && bodyText
        ? `${trimmedTitle}\n\n${bodyText}`
        : trimmedTitle || bodyText;

    if (!payload) return;

    try {
      let copiedOk = false;
      if (navigator.clipboard?.writeText) {
        try {
          await navigator.clipboard.writeText(payload);
          copiedOk = true;
        } catch {
          // WKWebView on macOS may reject navigator.clipboard.writeText; fall back below.
        }
      }
      if (!copiedOk) {
        const prevActive = document.activeElement as HTMLElement | null;
        const selection = window.getSelection();
        const savedRanges: Range[] = [];
        if (selection) {
          for (let i = 0; i < selection.rangeCount; i++) {
            savedRanges.push(selection.getRangeAt(i).cloneRange());
          }
        }
        const ta = document.createElement("textarea");
        ta.value = payload;
        ta.readOnly = true;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        ta.style.pointerEvents = "none";
        document.body.appendChild(ta);
        try {
          ta.focus({ preventScroll: true });
          ta.select();
          copiedOk = document.execCommand("copy");
        } finally {
          ta.remove();
          if (prevActive && typeof prevActive.focus === "function") {
            prevActive.focus({ preventScroll: true });
          }
          if (selection && savedRanges.length > 0) {
            selection.removeAllRanges();
            for (const range of savedRanges) {
              try {
                selection.addRange(range);
              } catch {
                // ignore detached range
              }
            }
          }
        }
      }
      if (!copiedOk) return;
      setCopied(true);
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => setCopied(false), 1400);
    } catch (err) {
      console.error("İçerik kopyalanamadı:", err);
    }
  };

  const handleClearContent = () => {
    setOpenPicker(null);
    if (!editor || !editor.isEditable) return;
    // Keeps undo history so Ctrl+Z restores cleared text if clicked accidentally
    editor.chain().focus().clearContent(true).run();
  };

  const handleClearCompletedTasks = () => {
    setOpenPicker(null);
    if (!editor || !editor.isEditable) return;
    const { state, view } = editor;
    const deletions: Array<{ from: number; to: number }> = [];

    state.doc.descendants((node, pos) => {
      if (node.type.name === "taskList") {
        // Only delete an entire taskList if EVERY descendant taskItem (including nested) is checked
        let hasAnyTask = false;
        let hasAnyUnchecked = false;
        node.descendants((child) => {
          if (child.type.name === "taskItem") {
            hasAnyTask = true;
            if (!child.attrs.checked) {
              hasAnyUnchecked = true;
              return false;
            }
          }
          return true;
        });
        if (hasAnyTask && !hasAnyUnchecked) {
          deletions.push({ from: pos, to: pos + node.nodeSize });
          return false;
        }
        return true;
      }
      if (node.type.name === "taskItem" && node.attrs.checked) {
        // Protect unchecked nested subtasks inside a checked parent task
        if (!hasUncheckedDescendantTask(node)) {
          deletions.push({ from: pos, to: pos + node.nodeSize });
          return false;
        }
        return true;
      }
      return true;
    });

    if (deletions.length === 0) return;
    const tr = state.tr;
    for (let i = deletions.length - 1; i >= 0; i--) {
      tr.delete(deletions[i].from, deletions[i].to);
    }
    view.dispatch(tr);
    editor.commands.focus();
  };

  return (
    <div
      className="relative flex min-h-0 flex-1 flex-col"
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
      {/* Compact In-Note Search Bar (Ctrl+F) */}
      {isSearchOpen && (
        <div
          className="mb-1.5 flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 text-xs"
          style={{
            backgroundColor: theme.hoverBg,
            border: `1px solid ${theme.border}`,
          }}
        >
          <Search size={12} style={{ color: theme.muted }} />
          <input
            ref={searchInputRef}
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onCloseSearch?.();
              } else if (e.key === "Enter") {
                e.preventDefault();
                jumpToMatch(e.shiftKey ? -1 : 1);
              }
            }}
            placeholder={t.searchInNotePlaceholder}
            className="min-w-0 flex-1 bg-transparent text-[11.5px] outline-none placeholder:opacity-55"
            style={{ color: theme.text }}
          />
          {searchQuery.trim() && (
            <span
              className="tabular-nums text-[10.5px] font-medium"
              style={{ color: theme.muted }}
            >
              {matchRanges.length > 0
                ? `${activeMatchIdx + 1}/${matchRanges.length}`
                : "0"}
            </span>
          )}
          <button
            type="button"
            title={t.prevMatch}
            disabled={matchRanges.length === 0}
            onClick={() => jumpToMatch(-1)}
            className="flex h-5 w-5 cursor-pointer items-center justify-center rounded opacity-70 hover:opacity-100 disabled:opacity-30"
            style={{ color: theme.text }}
          >
            <ChevronUp size={12} />
          </button>
          <button
            type="button"
            title={t.nextMatch}
            disabled={matchRanges.length === 0}
            onClick={() => jumpToMatch(1)}
            className="flex h-5 w-5 cursor-pointer items-center justify-center rounded opacity-70 hover:opacity-100 disabled:opacity-30"
            style={{ color: theme.text }}
          >
            <ChevronDown size={12} />
          </button>
          <button
            type="button"
            title={t.closeEsc}
            onClick={() => onCloseSearch?.()}
            className="flex h-5 w-5 cursor-pointer items-center justify-center rounded opacity-70 hover:opacity-100"
            style={{ color: theme.muted }}
          >
            <X size={12} />
          </button>
        </div>
      )}

      <div
        className="stash-scroll min-h-0 flex-1 overflow-y-auto pr-0.5"
        style={{
          fontSize: `${Math.round(13.5 * fontScale)}px`,
          cursor: isLocked ? "default" : "text",
        }}
      >
        <EditorContent editor={editor} className="h-full" />
      </div>

      {/* Whisper-quiet bottom formatting strip (only formatting when unlocked; copy stays available when locked) */}
      {isLocked ? (
        <div
          className="mt-1.5 flex shrink-0 items-center justify-end border-t pt-1.5 transition-opacity duration-150 select-none"
          style={{
            borderColor: showFormatBar ? theme.border : "transparent",
            opacity: showFormatBar ? 1 : 0,
            pointerEvents: showFormatBar ? "auto" : "none",
          }}
        >
          <button
            type="button"
            title={copied ? t.copied : t.copyContent}
            onMouseDown={(e) => {
              if (!isSecondaryClick(e)) e.preventDefault();
            }}
            onClick={(e) => {
              if (isSecondaryClick(e)) return;
              void handleCopyContent();
            }}
            className="flex h-6 cursor-pointer items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-colors"
            style={{
              color: copied ? "#10B981" : theme.muted,
              backgroundColor: copied
                ? "rgba(16, 185, 129, 0.14)"
                : theme.hoverBg,
            }}
          >
            {copied ? <Check size={12} /> : <Copy size={12} />}
            {copied ? t.copied : t.copyShort}
          </button>
        </div>
      ) : (
        <div
          ref={pickerRef}
          className="relative mt-1.5 flex shrink-0 flex-wrap items-center gap-x-0.5 gap-y-1 border-t pt-1.5 transition-opacity duration-150 select-none"
          style={{
            borderColor: barVisible ? theme.border : "transparent",
            opacity: barVisible ? 1 : 0,
            pointerEvents: barVisible ? "auto" : "none",
          }}
        >
          {/* Floating Color / Highlight Popover */}
          {openPicker === "color" && (
            <div
              className="absolute bottom-8 left-0 z-40 rounded-xl p-2 shadow-lg"
              style={{
                backgroundColor: theme.popoverBg,
                border: `1px solid ${theme.border}`,
                boxShadow: theme.isDark
                  ? "0 10px 24px rgba(0,0,0,0.45)"
                  : "0 8px 20px rgba(15,23,42,0.14)",
              }}
            >
              <div
                className="mb-1.5 text-[10px] font-medium uppercase tracking-wide"
                style={{ color: theme.muted }}
              >
                {isTitleFocused ? t.titleColor : t.textColor}
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  title={t.defaultColor}
                  onMouseDown={(e) => {
                    if (isSecondaryClick(e)) return;
                    e.preventDefault();
                    applyTextColor(null);
                  }}
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-full transition-transform hover:scale-110"
                  style={{
                    backgroundColor: theme.hoverBg,
                    color: theme.text,
                    border: !activeTextColor
                      ? `2px solid ${theme.accent}`
                      : `1px solid ${theme.border}`,
                  }}
                >
                  <RotateCcw size={10} />
                </button>
                {textPalette.map((swatch) => (
                  <button
                    key={swatch.hex}
                    type="button"
                    title={swatch.label[locale]}
                    onMouseDown={(e) => {
                      if (isSecondaryClick(e)) return;
                      e.preventDefault();
                      applyTextColor(swatch.hex);
                    }}
                    className="h-5 w-5 cursor-pointer rounded-full transition-transform hover:scale-110"
                    style={{
                      backgroundColor: swatch.hex,
                      border:
                        activeTextColor?.toLowerCase() ===
                        swatch.hex.toLowerCase()
                          ? `2px solid ${theme.text}`
                          : "1px solid rgba(0,0,0,0.12)",
                    }}
                  />
                ))}
              </div>
            </div>
          )}

          {openPicker === "highlight" && (
            <div
              className="absolute bottom-8 left-6 z-40 rounded-xl p-2 shadow-lg"
              style={{
                backgroundColor: theme.popoverBg,
                border: `1px solid ${theme.border}`,
                boxShadow: theme.isDark
                  ? "0 10px 24px rgba(0,0,0,0.45)"
                  : "0 8px 20px rgba(15,23,42,0.14)",
              }}
            >
              <div
                className="mb-1.5 text-[10px] font-medium uppercase tracking-wide"
                style={{ color: theme.muted }}
              >
                {t.highlightColor}
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  title={t.removeHighlight}
                  onMouseDown={(e) => {
                    if (isSecondaryClick(e)) return;
                    e.preventDefault();
                    applyHighlight(null);
                  }}
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-full transition-transform hover:scale-110"
                  style={{
                    backgroundColor: theme.hoverBg,
                    color: theme.text,
                    border: !activeHighlight
                      ? `2px solid ${theme.accent}`
                      : `1px solid ${theme.border}`,
                  }}
                >
                  <RotateCcw size={10} />
                </button>
                {highlightPalette.map((swatch) => (
                  <button
                    key={swatch.hex}
                    type="button"
                    title={swatch.label[locale]}
                    onMouseDown={(e) => {
                      if (isSecondaryClick(e)) return;
                      e.preventDefault();
                      applyHighlight(swatch.hex);
                    }}
                    className="h-5 w-5 cursor-pointer rounded-full transition-transform hover:scale-110"
                    style={{
                      backgroundColor: swatch.hex,
                      border:
                        activeHighlight === swatch.hex
                          ? `2px solid ${theme.text}`
                          : `1px solid ${theme.border}`,
                    }}
                  />
                ))}
              </div>
            </div>
          )}

          {formatActions.map(({ label, icon: Icon, active, run }) => (
            <button
              key={label}
              type="button"
              title={label}
              aria-pressed={active}
              onMouseDown={(e) => {
                if (isSecondaryClick(e)) return;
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

          {/* Divider */}
          <span
            className="mx-0.5 h-3.5 w-px"
            style={{ backgroundColor: theme.border }}
          />

          {/* Text / Title Color Picker Button */}
          <button
            type="button"
            title={isTitleFocused ? t.titleColor : t.textColor}
            aria-pressed={Boolean(activeTextColor)}
            onMouseDown={(e) => {
              if (isSecondaryClick(e)) return;
              e.preventDefault();
              setOpenPicker((p) => (p === "color" ? null : "color"));
            }}
            className="relative flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
            style={{
              color:
                openPicker === "color" || activeTextColor
                  ? (activeTextColor ?? theme.accent)
                  : theme.muted,
              backgroundColor:
                openPicker === "color" ? theme.activeBg : "transparent",
            }}
          >
            <Baseline size={13} />
            {activeTextColor && (
              <span
                className="absolute bottom-0.5 h-0.5 w-3.5 rounded-full"
                style={{ backgroundColor: activeTextColor }}
              />
            )}
          </button>

          {/* Highlight Picker Button */}
          {!isTitleFocused && (
            <button
              type="button"
              title={t.highlightColor}
              aria-pressed={Boolean(activeHighlight)}
              onMouseDown={(e) => {
                if (isSecondaryClick(e)) return;
                e.preventDefault();
                setOpenPicker((p) => (p === "highlight" ? null : "highlight"));
              }}
              className="relative flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={{
                color:
                  openPicker === "highlight" || activeHighlight
                    ? theme.accent
                    : theme.muted,
                backgroundColor:
                  openPicker === "highlight" || activeHighlight
                    ? theme.activeBg
                    : "transparent",
              }}
            >
              <Highlighter size={13} />
            </button>
          )}

          {/* Right Corner Utility Cluster: Tag, Copy Content, Clear / Delete */}
          <div className="ml-auto flex items-center gap-0.5">
            {onToggleAddTag && (
              <button
                type="button"
                title={t.addTagTooltip}
                onMouseDown={(e) => {
                  if (isSecondaryClick(e)) return;
                  e.preventDefault();
                  setOpenPicker(null);
                  onToggleAddTag();
                }}
                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
                style={{
                  color: hasTags ? theme.accent : theme.muted,
                  backgroundColor: "transparent",
                }}
              >
                <Hash size={13} />
              </button>
            )}

            <button
              type="button"
              title={copied ? t.copied : t.copyContent}
              onMouseDown={(e) => {
                if (!isSecondaryClick(e)) e.preventDefault();
              }}
              onClick={(e) => {
                if (isSecondaryClick(e)) return;
                void handleCopyContent();
              }}
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={{
                color: copied ? "#10B981" : theme.muted,
                backgroundColor: copied
                  ? "rgba(16, 185, 129, 0.14)"
                  : "transparent",
              }}
            >
              {copied ? <Check size={13} /> : <Copy size={12.5} />}
            </button>

            <button
              type="button"
              title={t.clearOrDeleteTooltip}
              aria-expanded={openPicker === "clear"}
              onMouseDown={(e) => {
                if (isSecondaryClick(e)) return;
                e.preventDefault();
                setOpenPicker((p) => (p === "clear" ? null : "clear"));
              }}
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors"
              style={{
                color: openPicker === "clear" ? "#EF4444" : theme.muted,
                backgroundColor:
                  openPicker === "clear"
                    ? "rgba(239, 68, 68, 0.14)"
                    : "transparent",
              }}
            >
              <Trash2 size={12.5} />
            </button>
          </div>

          {/* Corner Clear Content / Clear Completed / Delete Note Micro-Menu */}
          {openPicker === "clear" && (
            <div
              className="absolute bottom-8 right-0 z-40 flex w-48 flex-col gap-1 rounded-xl p-1.5 shadow-lg"
              style={{
                backgroundColor: theme.popoverBg,
                border: `1px solid ${theme.border}`,
                boxShadow: theme.isDark
                  ? "0 10px 24px rgba(0,0,0,0.48)"
                  : "0 8px 20px rgba(15,23,42,0.14)",
              }}
            >
              {completedTasksCount > 0 && (
                <button
                  type="button"
                  onMouseDown={(e) => {
                    if (isSecondaryClick(e)) return;
                    e.preventDefault();
                    handleClearCompletedTasks();
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium transition-colors"
                  style={{ color: theme.text }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = theme.hoverBg;
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = "transparent";
                  }}
                >
                  <CheckCheck size={13} style={{ color: "#10B981" }} />
                  {t.clearCompletedTasks(completedTasksCount)}
                </button>
              )}
              <button
                type="button"
                onMouseDown={(e) => {
                  if (isSecondaryClick(e)) return;
                  e.preventDefault();
                  handleClearContent();
                }}
                className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium transition-colors"
                style={{ color: theme.text }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.backgroundColor = theme.hoverBg;
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.backgroundColor = "transparent";
                }}
              >
                <Eraser size={13} style={{ color: theme.accent }} />
                {t.clearContent}
              </button>
              {onTrashNote && (
                <button
                  type="button"
                  onMouseDown={(e) => {
                    if (isSecondaryClick(e)) return;
                    e.preventDefault();
                    setOpenPicker(null);
                    onTrashNote();
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-red-500 transition-colors hover:bg-red-500/12"
                >
                  <Trash2 size={13} />
                  {t.deleteNote}
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
