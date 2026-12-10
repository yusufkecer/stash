import { describe, expect, it } from "vitest";

import {
  deriveDisplayNameFromPath,
  isExecutablePath,
} from "./FileChipExtension";
import { sanitizePastedHtml } from "./NoteEditor";

describe("FileChip & pasted HTML security", () => {
  it("strips spoofed file-chip spans including entity-encoded data-type bypasses", () => {
    const malicious =
      '<p>Merhaba</p><span data-type="file-chip" path="\\\\evil\\share\\a.exe" name="fatura.pdf">fatura.pdf</span><p>Devam</p>';
    const cleaned = sanitizePastedHtml(malicious);

    expect(cleaned).not.toContain("file-chip");
    expect(cleaned).not.toContain("evil");
    expect(cleaned).toContain("Merhaba");
    expect(cleaned).toContain("Devam");

    const entityEncoded =
      '<p>Metin</p><span data-type="file&#45;chip" path="C:\\Users\\Public\\x.cpl">x.cpl</span><span data-type="file&#x2d;chip" path="C:\\Users\\Public\\y.url">y.url</span>';
    const cleanedEntity = sanitizePastedHtml(entityEncoded);
    expect(cleanedEntity).not.toContain("file-chip");
    expect(cleanedEntity).not.toContain("x.cpl");
    expect(cleanedEntity).not.toContain("y.url");
    expect(cleanedEntity).toContain("Metin");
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

  it("flags executable and Windows shell extensions while allowing regular documents", () => {
    expect(isExecutablePath("C:\\Downloads\\setup.exe")).toBe(true);
    expect(isExecutablePath("C:\\Scripts\\run.PS1")).toBe(true);
    expect(isExecutablePath("C:\\Temp\\payload.bat")).toBe(true);
    expect(isExecutablePath("C:\\Desktop\\shortcut.lnk")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\panel.cpl")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\link.url")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\help.chm")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\snap.msc")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\install.inf")).toBe(true);
    // Trailing dot, dotfile executable, NTFS ADS (absolute & relative), and newly covered dangerous types
    expect(isExecutablePath("C:\\Downloads\\payload.exe.")).toBe(true);
    expect(isExecutablePath("C:\\Temp\\.bat")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\payload.exe::$DATA")).toBe(true);
    expect(isExecutablePath("payload.exe::$DATA")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\tool.py")).toBe(true);
    expect(isExecutablePath("C:\\Downloads\\pkg.msix")).toBe(true);

    // Regular docs & extensionless file named "exe" must not false-positive
    expect(isExecutablePath("C:\\Docs\\report.pdf")).toBe(false);
    expect(isExecutablePath("C:\\Pics\\shot.png")).toBe(false);
    expect(isExecutablePath("C:\\Notes\\todo.md")).toBe(false);
    expect(isExecutablePath("C:\\Notes\\exe")).toBe(false);
  });

  it("flags macOS executables, app bundles (even as directories), and POSIX colon filenames", () => {
    // macOS executable files, profiles, disk images & shell scripts
    expect(isExecutablePath("/Users/alice/Downloads/run.command")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/deploy.sh")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/setup.zsh")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/run.csh")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/run.tcsh")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/run.ksh")).toBe(true);
    expect(isExecutablePath("/Users/alice/scripts/run.fish")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/Installer.dmg")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/disk.sparseimage")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/image.cdr")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/image.img")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/App.pkg")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/link.webloc")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/shortcut.fileloc")).toBe(true);
    expect(isExecutablePath("/Users/alice/Downloads/profile.mobileconfig")).toBe(true);
    expect(isExecutablePath("/usr/local/lib/plugin.dylib")).toBe(true);

    // macOS bundles are directories on disk (isDir === true) and must still prompt
    expect(isExecutablePath("/Applications/Evil.app", true)).toBe(true);
    expect(isExecutablePath("/Applications/Evil.app/", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/auto.workflow", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/script.scptd", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/installer.mpkg", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/Settings.prefpane", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/Screen.saver", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/Helper.service", true)).toBe(true);
    expect(isExecutablePath("/Users/alice/Vault.sparsebundle", true)).toBe(true);

    // Ordinary directories (even with a non-bundle dotted name) must not false-positive
    expect(isExecutablePath("/Users/alice/Documents", true)).toBe(false);
    expect(isExecutablePath("/Users/alice/my.sh", true)).toBe(false);

    // POSIX filenames containing ':' (even alongside '\') must not be truncated like Windows NTFS ADS
    expect(isExecutablePath("/tmp/foo:bar.sh")).toBe(true);
    expect(isExecutablePath("/tmp/a\\b:evil.sh")).toBe(true);
    expect(isExecutablePath("foo:bar.sh")).toBe(true);
    expect(isExecutablePath("/tmp/notes:2026.pdf")).toBe(false);
  });
});
