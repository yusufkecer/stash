import { describe, expect, it } from "vitest";

import { getNoteTemplates, NOTE_TEMPLATES } from "./templates";
import { NOTE_THEMES } from "./themes";

describe("note templates", () => {
  it("offers the same five templates in both languages", () => {
    const ids = ["daily-plan", "meeting-notes", "code-snippet", "quick-checklist", "account-details"];
    expect(getNoteTemplates("tr").map((t) => t.id)).toEqual(ids);
    expect(getNoteTemplates("en").map((t) => t.id)).toEqual(ids);
    expect(NOTE_TEMPLATES.map((t) => t.id)).toEqual(ids);
  });

  it.each(["tr", "en"] as const)("builds complete notes in %s", (locale) => {
    for (const template of getNoteTemplates(locale)) {
      const input = template.build();
      expect(input.title?.trim(), template.id).toBeTruthy();
      expect(input.content?.trim(), template.id).toBeTruthy();
      expect(input.plain_text?.trim(), template.id).toBeTruthy();
      // The note gets the color and tags the template shows
      expect(input.color).toBe(template.color);
      expect(input.tags).toEqual(template.tags);
      expect(NOTE_THEMES[template.color]).toBeDefined();
      expect(template.name.trim()).not.toBe("");
      expect(template.description.trim()).not.toBe("");
    }
  });

  it("dates the daily plan and the meeting note in the note's language", () => {
    const [daily, meeting] = getNoteTemplates("en");
    const today = new Date().toLocaleDateString("en-US", { day: "numeric", month: "long" });
    expect(daily.build().title).toContain(today);
    expect(meeting.build().title).toContain(today);
  });

  it("writes its checklists as task items the editor understands", () => {
    const checklist = getNoteTemplates("tr").find((t) => t.id === "quick-checklist")!;
    const html = checklist.build().content!;
    expect(html).toContain('data-type="taskList"');
    expect(html).toContain('data-type="taskItem"');
    expect(html).not.toContain('data-checked="true"');
  });

  it("builds a fresh note each time", () => {
    const [daily] = getNoteTemplates("tr");
    expect(daily.build()).not.toBe(daily.build());
  });
});
