import {
  getText,
  getTextBetween,
  getTextSerializersFromSchema,
  Mark,
  mergeAttributes,
  type Editor,
} from "@tiptap/core";
import type { Mark as PMMark, Node as PMNode } from "@tiptap/pm/model";
import {
  Plugin,
  PluginKey,
  type EditorState,
  type Transaction,
} from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

import { copyText, isCopyingText } from "@/lib/clipboard";
import { SECRET_MASK } from "@/lib/copyable";
import { getMessages } from "@/lib/i18n";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    copyable: {
      /** Makes the selection a copyable value, or plain text again if it already is one. */
      toggleCopyable: () => ReturnType;
      /** Makes the selection a secret value, or plain text again if it already is one. */
      toggleSecret: () => ReturnType;
    };
  }
}

export interface CopyableRange {
  from: number;
  to: number;
  secret: boolean;
}

const NAME = "copyable";
/** How long the copy button shows its check mark, as for "Copy Content". */
const COPIED_MS = 1400;

/**
 * Every copyable value in the document, each as one range even when parts of it carry other
 * marks or it holds a line break.
 */
export function findCopyableRanges(doc: PMNode): CopyableRange[] {
  const ranges: CopyableRange[] = [];
  doc.descendants((node, pos) => {
    if (!node.isInline) return true;
    const mark = node.marks.find((m) => m.type.name === NAME);
    if (!mark) return false;
    const secret = Boolean(mark.attrs.secret);
    const last = ranges[ranges.length - 1];
    if (last && last.to === pos && last.secret === secret) {
      last.to = pos + node.nodeSize;
    } else {
      ranges.push({ from: pos, to: pos + node.nodeSize, secret });
    }
    return false;
  });
  return ranges;
}

/** True for a text node that is part of a secret value. */
export function isSecretText(node: PMNode): boolean {
  return node.marks.some((m) => m.type.name === NAME && Boolean(m.attrs.secret));
}

/**
 * The editor's text as `getText({ blockSeparator: "\n" })` gives it, with every secret value
 * replaced by the mask: this is what is stored as the note's plain text and searched.
 */
export function maskedPlainText(editor: Editor): string {
  const { state, schema } = editor;
  const secrets = findCopyableRanges(state.doc).filter((r) => r.secret);
  let doc = state.doc;
  if (secrets.length > 0) {
    const tr = state.tr;
    for (let i = secrets.length - 1; i >= 0; i--) {
      tr.insertText(SECRET_MASK, secrets[i].from, secrets[i].to);
    }
    doc = tr.doc;
  }
  return getText(doc, {
    blockSeparator: "\n",
    textSerializers: getTextSerializersFromSchema(schema),
  });
}

interface RevealState {
  /** Starts of the secret values shown with the eye button. */
  shown: number[];
  focused: boolean;
  /**
   * Set when a value was started on an empty caret: what is typed next goes into it, though
   * the mark is not inclusive (so text typed after a finished value stays outside it).
   */
  typing: { secret: boolean } | null;
}

type RevealMeta =
  | { toggle: number }
  | { hideAll: true }
  | { typing: boolean }
  | { stopTyping: true };

/** The value whose end is right before `pos`, if it is of the kind being typed. */
function typedMarkBefore(state: EditorState, pos: number): PMMark | undefined {
  const typing = copyableKey.getState(state)?.typing;
  if (!typing) return undefined;
  return state.doc
    .resolve(pos)
    .nodeBefore?.marks.find(
      (m) => m.type.name === NAME && Boolean(m.attrs.secret) === typing.secret
    );
}

export const copyableKey = new PluginKey<RevealState>("stashCopyable");

const svg = (body: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

// Lucide icons (ISC license): the widgets are plain DOM, so they cannot use lucide-react
const ICON_COPY = svg(
  '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>'
);
const ICON_CHECK = svg('<path d="M20 6 9 17l-5-5"/>');
const ICON_EYE = svg(
  '<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>'
);
const ICON_EYE_OFF = svg(
  '<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>'
);

function messages() {
  return getMessages(document.documentElement.lang === "en" ? "en" : "tr");
}

function isRevealed(state: EditorState, range: CopyableRange): boolean {
  const reveal = copyableKey.getState(state);
  if (!reveal) return false;
  if (reveal.shown.includes(range.from)) return true;
  // The value being edited is shown: nobody can edit a row of dots
  if (!reveal.focused) return false;
  const { from, to } = state.selection;
  if (from === to) {
    if (from > range.from && from < range.to) return true;
    // A caret only beside the value (at the end of its line, say) types outside it: still
    // dots. Except right after a value being typed, or after a one-character value, which
    // has no position inside it
    return from === range.to && (reveal.typing !== null || range.to - range.from === 1);
  }
  return from >= range.from && to <= range.to;
}

/** The finder of each eye button's value, so the button is updated in place. */
const eyeRanges = new WeakMap<HTMLElement, () => CopyableRange | undefined>();

/** Draws an eye button as showing or hiding its value. */
function setEye(eye: HTMLElement, revealed: boolean) {
  const pressed = revealed ? "true" : "false";
  if (eye.getAttribute("aria-pressed") === pressed) return;
  const t = messages();
  const label = revealed ? t.hideValue : t.revealValue;
  eye.setAttribute("aria-pressed", pressed);
  eye.title = label;
  eye.setAttribute("aria-label", label);
  eye.innerHTML = revealed ? ICON_EYE_OFF : ICON_EYE;
}

function actionButton(className: string, label: string, icon: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = `stash-copyable-btn ${className}`;
  button.title = label;
  button.setAttribute("aria-label", label);
  button.innerHTML = icon;
  // Keep the caret and the editor's focus where they are
  button.addEventListener("mousedown", (e) => {
    e.preventDefault();
    e.stopPropagation();
  });
  return button;
}

/** The copy (and, for a secret, show/hide) buttons drawn at the end of a value, inside its pill. */
function actionsWidget(secret: boolean, revealed: boolean) {
  return (view: EditorView, getPos: () => number | undefined) => {
    const t = messages();
    const wrap = document.createElement("span");
    wrap.className = "stash-copyable-actions";
    wrap.contentEditable = "false";

    const rangeHere = () => {
      const pos = getPos();
      if (pos === undefined) return undefined;
      return findCopyableRanges(view.state.doc).find((r) => r.to === pos);
    };

    if (secret) {
      const eye = actionButton("stash-copyable-reveal", t.revealValue, ICON_EYE);
      setEye(eye, revealed);
      eyeRanges.set(eye, rangeHere);
      eye.addEventListener("click", (e) => {
        e.preventDefault();
        const range = rangeHere();
        if (!range) return;
        view.dispatch(
          view.state.tr
            .setMeta(copyableKey, { toggle: range.from } satisfies RevealMeta)
            .setMeta("addToHistory", false)
        );
      });
      wrap.appendChild(eye);
    }

    const copy = actionButton("stash-copyable-copy", t.copyValue, ICON_COPY);
    let timer: number | undefined;
    copy.addEventListener("click", (e) => {
      e.preventDefault();
      const range = rangeHere();
      if (!range) return;
      const value = getTextBetween(view.state.doc, range, {
        blockSeparator: "\n",
        textSerializers: getTextSerializersFromSchema(view.state.schema),
      });
      void copyText(value)
        .then(() => {
          copy.classList.add("is-copied");
          copy.innerHTML = ICON_CHECK;
          copy.title = t.copied;
          window.clearTimeout(timer);
          timer = window.setTimeout(() => {
            copy.classList.remove("is-copied");
            copy.innerHTML = ICON_COPY;
            copy.title = t.copyValue;
          }, COPIED_MS);
        })
        .catch((err) => console.error("Değer kopyalanamadı:", err));
    });
    wrap.appendChild(copy);
    return wrap;
  };
}

/**
 * A value in a note that can be copied with one click: `<span data-type="copyable">`.
 * A secret one (`data-secret="true"`) is drawn as dots until it is shown, and is masked in
 * the note's plain text, search and previews; it is still stored in the note as it is.
 */
export const CopyableExtension = Mark.create({
  name: NAME,
  // Outermost mark, so a value that is partly bold still draws as one pill
  priority: 1100,
  inclusive: false,

  addAttributes() {
    return {
      secret: {
        default: false,
        parseHTML: (el) => el.getAttribute("data-secret") === "true",
        renderHTML: (attrs) => (attrs.secret ? { "data-secret": "true" } : {}),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'span[data-type="copyable"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes({ "data-type": NAME }, HTMLAttributes), 0];
  },

  addCommands() {
    const name = this.name;
    const setValue =
      (secret: boolean) =>
      ({
        editor,
        commands,
        tr,
      }: {
        editor: Editor;
        commands: Editor["commands"];
        tr: Transaction;
      }) => {
        const empty = editor.state.selection.empty;
        const typing = copyableKey.getState(editor.state)?.typing;
        if (empty && typing?.secret === secret) {
          // Pressed again while typing a value: what comes next is plain text
          commands.unsetMark(name);
          tr.setMeta(copyableKey, { stopTyping: true } satisfies RevealMeta);
          return true;
        }
        if (editor.isActive(name, { secret })) {
          return commands.unsetMark(name, { extendEmptyMarkRange: true });
        }
        // Inline code takes no other marks
        if (editor.isActive("code")) commands.unsetMark("code");
        if (editor.isActive(name)) commands.extendMarkRange(name);
        // On an empty caret the value is typed next: keep what is typed inside it
        if (empty) tr.setMeta(copyableKey, { typing: secret } satisfies RevealMeta);
        return commands.setMark(name, { secret });
      };
    return {
      toggleCopyable: () => setValue(false),
      toggleSecret: () => setValue(true),
    };
  },

  addKeyboardShortcuts() {
    return {
      "Mod-Alt-c": () => this.editor.commands.toggleCopyable(),
      "Mod-Alt-s": () => this.editor.commands.toggleSecret(),
    };
  },

  addProseMirrorPlugins() {
    return [
      new Plugin<RevealState>({
        key: copyableKey,
        state: {
          init: () => ({ shown: [], focused: false, typing: null }),
          apply(tr, prev) {
            let { shown, focused, typing } = prev;
            if (tr.getMeta("focus")) focused = true;
            // Moving the caret away ends a value being typed
            if (tr.selectionSet && !tr.docChanged) typing = null;
            if (tr.getMeta("blur")) {
              focused = false;
              if (!isCopyingText()) typing = null;
              // Copying through a hidden textarea takes the focus for a moment: that is not
              // the user leaving, so a value they showed stays shown
              if (!isCopyingText()) shown = [];
            }
            if (tr.docChanged && shown.length > 0) {
              shown = shown.map((pos) => tr.mapping.map(pos, 1));
            }
            const meta = tr.getMeta(copyableKey) as RevealMeta | undefined;
            if (meta && "toggle" in meta) {
              shown = shown.includes(meta.toggle)
                ? shown.filter((p) => p !== meta.toggle)
                : [...shown, meta.toggle];
            } else if (meta && "hideAll" in meta) {
              shown = [];
            } else if (meta && "typing" in meta) {
              typing = { secret: meta.typing };
            } else if (meta && "stopTyping" in meta) {
              typing = null;
            }
            return shown === prev.shown && focused === prev.focused && typing === prev.typing
              ? prev
              : { shown, focused, typing };
          },
        },
        props: {
          // Text typed right after a value started on an empty caret goes into that value
          handleTextInput(view, from, to, text) {
            if (from !== to) return false;
            if (view.state.storedMarks?.some((m) => m.type.name === NAME)) return false;
            const mark = typedMarkBefore(view.state, from);
            if (!mark) return false;
            view.dispatch(
              view.state.tr.insertText(text, from, to).addMark(from, from + text.length, mark)
            );
            return true;
          },
          decorations(state) {
            const ranges = findCopyableRanges(state.doc);
            if (ranges.length === 0) return DecorationSet.empty;
            const decos: Decoration[] = [];
            for (const range of ranges) {
              const mark = state.doc
                .nodeAt(range.from)
                ?.marks.find((m) => m.type.name === NAME);
              const revealed = range.secret && isRevealed(state, range);
              if (revealed) {
                decos.push(
                  Decoration.inline(range.from, range.to, {
                    class: "stash-secret-revealed",
                  })
                );
              }
              decos.push(
                Decoration.widget(range.to, actionsWidget(range.secret, revealed), {
                  side: -1,
                  marks: mark ? [mark] : [],
                  // One key per value, so one value's buttons are never reused for another.
                  // Showing it does not change the key: the eye button is updated in place, so
                  // it keeps the keyboard focus
                  key: `copyable-${range.from}-${range.secret ? "s" : "p"}`,
                  ignoreSelection: true,
                  stopEvent: () => true,
                })
              );
            }
            return DecorationSet.create(state.doc, decos);
          },
        },
        view(view) {
          // A value shown with the eye button hides again on a click anywhere but its buttons,
          // also in a locked note, whose editor never takes focus
          const hideAll = (e: Event) => {
            if (e.target instanceof Element && e.target.closest(".stash-copyable-actions")) {
              return;
            }
            if ((copyableKey.getState(view.state)?.shown.length ?? 0) === 0) return;
            view.dispatch(
              view.state.tr
                .setMeta(copyableKey, { hideAll: true } satisfies RevealMeta)
                .setMeta("addToHistory", false)
            );
          };
          document.addEventListener("mousedown", hideAll, true);
          window.addEventListener("blur", hideAll);
          return {
            update(view) {
              view.dom
                .querySelectorAll<HTMLElement>(".stash-copyable-reveal")
                .forEach((eye) => {
                  const range = eyeRanges.get(eye)?.();
                  if (range) setEye(eye, isRevealed(view.state, range));
                });
            },
            destroy() {
              document.removeEventListener("mousedown", hideAll, true);
              window.removeEventListener("blur", hideAll);
            },
          };
        },
      }),
    ];
  },
});
