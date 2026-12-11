import { describe, expect, it } from "vitest";

import { SECRET_MASK } from "./copyable";
import { buildNotePreview, PREVIEW_MAX_LINE_CHARS, PREVIEW_MAX_LINES } from "./notePreview";

const task = (text: string, checked: boolean) =>
  `<li data-type="taskItem" data-checked="${checked}"><label><input type="checkbox"${
    checked ? ' checked="checked"' : ""
  }><span></span></label><div><p>${text}</p></div></li>`;

// The same cases are checked by `build_note_preview` tests in src-tauri/src/models/mod.rs
describe("buildNotePreview", () => {
  it("keeps headings, paragraphs and list items as separate lines", () => {
    const html =
      "<h2>Plan</h2><p>Ship the <strong>edge</strong> polish.</p>" +
      "<ul><li><p>First</p></li><li><p>Second</p></li></ul>";
    expect(buildNotePreview(html)).toEqual([
      { kind: "heading", text: "Plan", checked: false },
      { kind: "text", text: "Ship the edge polish.", checked: false },
      { kind: "bullet", text: "First", checked: false },
      { kind: "bullet", text: "Second", checked: false },
    ]);
  });

  it("marks checklist items as done or open", () => {
    const html = `<ul data-type="taskList">${task("Bump version", true)}${task("Tag release", false)}</ul>`;
    expect(buildNotePreview(html)).toEqual([
      { kind: "task", text: "Bump version", checked: true },
      { kind: "task", text: "Tag release", checked: false },
    ]);
  });

  it("keeps code blocks line by line with their indentation, entities decoded", () => {
    const html =
      '<pre><code class="language-ts">function f&lt;T&gt;() {\n\treturn 1 &amp;&amp; 2;\n}\n</code></pre><p>After</p>';
    expect(buildNotePreview(html)).toEqual([
      { kind: "code", text: "function f<T>() {", checked: false },
      { kind: "code", text: "  return 1 && 2;", checked: false },
      { kind: "code", text: "}", checked: false },
      { kind: "text", text: "After", checked: false },
    ]);
  });

  it("puts nested list items on their own lines", () => {
    const html = "<ul><li><p>Parent</p><ul><li><p>Child</p></li></ul></li><li><p>Next</p></li></ul>";
    expect(buildNotePreview(html).map((l) => l.text)).toEqual(["Parent", "Child", "Next"]);
  });

  it("skips empty paragraphs and collapses spaces, including &nbsp;", () => {
    const html = "<p></p><p>  a&nbsp;&nbsp;b  </p><p><br></p><p>c<br>d</p>";
    expect(buildNotePreview(html).map((l) => l.text)).toEqual(["a b", "c d"]);
  });

  it("does not read checklist markup written inside code", () => {
    const html = '<pre><code>&lt;li data-type="taskItem" data-checked="true"&gt;</code></pre>';
    expect(buildNotePreview(html)).toEqual([
      { kind: "code", text: '<li data-type="taskItem" data-checked="true">', checked: false },
    ]);
  });

  it("stops after the first lines and cuts long ones", () => {
    const html = Array.from({ length: 20 }, (_, i) => `<p>Line ${i}</p>`).join("");
    expect(buildNotePreview(html)).toHaveLength(PREVIEW_MAX_LINES);

    const long = buildNotePreview(`<p>${"ş".repeat(500)}</p>`)[0].text;
    expect(Array.from(long)).toHaveLength(PREVIEW_MAX_LINE_CHARS);
  });

  it("handles empty, plain-text and broken HTML without throwing", () => {
    expect(buildNotePreview("")).toEqual([]);
    expect(buildNotePreview("just text")).toEqual([{ kind: "text", text: "just text", checked: false }]);
    expect(buildNotePreview('<p title="a > b">ok</p><p>unclosed')).toEqual([
      { kind: "text", text: "ok", checked: false },
      { kind: "text", text: "unclosed", checked: false },
    ]);
    expect(buildNotePreview("<p>cut <a href='x")).toEqual([{ kind: "text", text: "cut", checked: false }]);
  });

  it("keeps the text of links, file chips and formatting marks", () => {
    const html =
      '<p>See <a href="https://x.dev">docs</a>, <span data-file-chip="" data-path="C:\\a.pdf">a.pdf</span> and <mark>this</mark></p>';
    expect(buildNotePreview(html)[0].text).toBe("See docs, a.pdf and this");
  });

  it("masks a secret value, also with a colored span inside it", () => {
    const html =
      '<p>Pin: <span data-type="copyable" data-secret="true"><span style="color: red">12</span>34</span> ok ' +
      '<span data-type="copyable">open</span></p>';
    expect(buildNotePreview(html)[0].text).toBe(`Pin: ${SECRET_MASK} ok open`);
  });
});
