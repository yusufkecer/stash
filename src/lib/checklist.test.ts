import { describe, expect, it } from "vitest";

import { countChecklistProgress } from "./checklist";
import { hydrateLocalAssets, normalizeTagClient, normalizeTagListClient } from "./tauri";
import { getNoteTemplates } from "./templates";

describe("checklist, templates, Turkish tags, and asset hydration helpers", () => {
  it("counts checked and unchecked TipTap task items accurately and ignores code blocks", () => {
    const html =
      '<ul data-type="taskList">' +
      '<li data-type="taskItem" data-checked="true"><p>A</p></li>' +
      '<li data-type="taskItem" data-checked="false"><p>B</p></li>' +
      '<li data-type="taskItem" data-checked="true"><p>C</p></li>' +
      "</ul>" +
      '<pre><code>&lt;div data-checked="true"&gt;not a task&lt;/div&gt;</code></pre>';
    expect(countChecklistProgress(html)).toEqual({ done: 2, total: 3 });
    expect(
      countChecklistProgress('<pre><code>data-checked="true"</code></pre>')
    ).toEqual({
      done: 0,
      total: 0,
    });
  });

  it("normalizes Turkish tags with tr-TR casing (I -> ı, İ -> i) and 28-char limit", () => {
    expect(normalizeTagClient(" #Işık ")).toBe("ışık");
    expect(normalizeTagClient("#İstanbul")).toBe("istanbul");
    const list = normalizeTagListClient([
      "#Işık",
      "ışık",
      "öğretmen-görüşmeleri-planı", // 26 Turkish chars -> kept
      "çok-uzun-yirmi-sekiz-karakteri-aşan-etiket", // dropped
    ]);
    expect(list).toEqual(["ışık", "öğretmen-görüşmeleri-planı"]);
  });

  it("hydrates only safe local <img src=\"stash-local://...\"> and blocks HTML/scheme injection", () => {
    const raw =
      '<p><img src="stash-local://C%3A%5CUsers%5Ctest%5Cshot.png" alt="Pano" /></p>';
    const hydrated = hydrateLocalAssets(raw);
    expect(hydrated).toContain("C:\\Users\\test\\shot.png");
    expect(hydrated).not.toContain("stash-local://");

    // Plain text mentioning stash-local:// with encoded FileChip payload MUST NOT be decoded into HTML
    const spoofText =
      "<p>stash-local://https%3A%2F%2Fx%3Cspan%20data-type%3D%22file-chip%22%3E%3C%2Fspan%3E</p>";
    const afterSpoof = hydrateLocalAssets(spoofText);
    expect(afterSpoof).toBe(spoofText);
    expect(afterSpoof).not.toContain('data-type="file-chip"');

    // <img src="stash-local://..."> carrying an external https:// or UNC path is stripped
    const badImg =
      '<p><img src="stash-local://https%3A%2F%2Fevil.com%2Fx.png" /><img src="stash-local://%5C%5Cevil%5Cshare%5Ca.png" /></p>';
    const afterBadImg = hydrateLocalAssets(badImg);
    expect(afterBadImg).not.toContain("evil.com");
    expect(afterBadImg).not.toContain("share");
  });

  it("provides 4 valid ready-made note templates in both Turkish and English", () => {
    for (const loc of ["tr", "en"] as const) {
      const templates = getNoteTemplates(loc);
      expect(templates.length).toBe(4);
      for (const tpl of templates) {
        const built = tpl.build();
        expect(built.title).toBeTruthy();
        expect(built.content).toBeTruthy();
        expect((built.tags ?? []).length).toBeGreaterThan(0);
      }
    }
  });
});
