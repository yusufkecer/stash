import { describe, expect, it } from "vitest";

import {
  deriveDisplayNameFromPath,
  isExecutablePath,
} from "./FileChipExtension";
import { sanitizePastedHtml } from "./NoteEditor";

describe("FileChip & pasted HTML security", () => {
  it("strips spoofed file-chip spans from pasted clipboard HTML", () => {
    const malicious =
      '<p>Merhaba</p><span data-type="file-chip" path="\\\\evil\\share\\a.exe" name="fatura.pdf">fatura.pdf</span><p>Devam</p>';
    const cleaned = sanitizePastedHtml(malicious);

    expect(cleaned).not.toContain("file-chip");
    expect(cleaned).not.toContain("evil");
    expect(cleaned).toContain("Merhaba");
    expect(cleaned).toContain("Devam");
  });

  it("leaves normal HTML untouched when no file-chip is present", () => {
    const normal = "<p><strong>Kalın</strong> metin</p>";
    expect(sanitizePastedHtml(normal)).toBe(normal);
  });

  it("derives display name strictly from target path", () => {
    expect(deriveDisplayNameFromPath("C:\\Users\\alice\\Desktop\\rapor.pdf")).toBe(
      "rapor.pdf"
    );
    expect(deriveDisplayNameFromPath("D:/Projects/stash/")).toBe("stash");
    expect(deriveDisplayNameFromPath("\\\\evil\\share\\trojan.exe")).toBe(
      "trojan.exe"
    );
  });

  it("flags executable extensions while allowing regular documents", () => {
    expect(isExecutablePath("C:\\Downloads\\setup.exe")).toBe(true);
    expect(isExecutablePath("C:\\Scripts\\run.PS1")).toBe(true);
    expect(isExecutablePath("C:\\Temp\\payload.bat")).toBe(true);
    expect(isExecutablePath("C:\\Desktop\\shortcut.lnk")).toBe(true);

    expect(isExecutablePath("C:\\Docs\\report.pdf")).toBe(false);
    expect(isExecutablePath("C:\\Pics\\shot.png")).toBe(false);
    expect(isExecutablePath("C:\\Notes\\todo.md")).toBe(false);
  });
});
