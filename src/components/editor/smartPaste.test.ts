import { describe, expect, it } from "vitest";

import {
  blobToDataUrl,
  isImageFilename,
  looksLikeCode,
} from "./smartPaste";

describe("smartPaste utilities", () => {
  describe("looksLikeCode", () => {
    it("detects TypeScript / JavaScript code snippets", () => {
      const snippet = `
export async function fetchNotes(userId: string) {
  const res = await fetch("/api/notes/" + userId);
  return res.json();
}`;
      expect(looksLikeCode(snippet)).toBe(true);
    });

    it("detects Rust structs and functions", () => {
      const snippet = `
pub struct Note {
    pub id: String,
    pub title: String,
}
impl Note {
    pub fn is_empty(&self) -> bool {
        self.title.is_empty()
    }
}`;
      expect(looksLikeCode(snippet)).toBe(true);
    });

    it("detects Python functions with indentation", () => {
      const snippet = `
def compute_total(items):
    total = 0
    for item in items:
        total += item
    return total`;
      expect(looksLikeCode(snippet)).toBe(true);
    });

    it("detects multi-line SQL queries", () => {
      const snippet = `
SELECT id, title
FROM notes
WHERE deleted_at IS NULL;`;
      expect(looksLikeCode(snippet)).toBe(true);
    });

    it("does NOT misclassify plain Turkish prose or shopping lists as code", () => {
      const prose = `Yarın sabah toplantı var.\nSunumu gözden geçirip ekibe göndermeyi unutma.`;
      const list = `Market listesi:\n- Süt\n- Kahve\n- Ekmek\n- Peynir`;
      const singleLine = `const x = 42;`;

      expect(looksLikeCode(prose)).toBe(false);
      expect(looksLikeCode(list)).toBe(false);
      expect(looksLikeCode(singleLine)).toBe(false);
      expect(looksLikeCode("")).toBe(false);
    });
  });

  describe("isImageFilename", () => {
    it("matches supported raster image extensions case-insensitively", () => {
      expect(isImageFilename("screenshot.png")).toBe(true);
      expect(isImageFilename("photo.JPG")).toBe(true);
      expect(isImageFilename("banner.jpeg")).toBe(true);
      expect(isImageFilename("clip.webp")).toBe(true);
      expect(isImageFilename("anim.GIF")).toBe(true);
      expect(isImageFilename("scan.tiff")).toBe(true);
      expect(isImageFilename("preview.TIF")).toBe(true);
      expect(isImageFilename("IMG_001.heic")).toBe(true);
      expect(isImageFilename("IMG_002.HEIF")).toBe(true);
    });

    it("rejects non-image files and paths without extensions", () => {
      expect(isImageFilename("notes.md")).toBe(false);
      expect(isImageFilename("archive.zip")).toBe(false);
      expect(isImageFilename("index.ts")).toBe(false);
      expect(isImageFilename("README")).toBe(false);
    });
  });

  describe("blobToDataUrl", () => {
    it("converts a Blob into a valid base64 data URL", async () => {
      const blob = new Blob(["stash-image-bytes"], { type: "image/png" });
      const dataUrl = await blobToDataUrl(blob);
      expect(dataUrl.startsWith("data:image/png;base64,")).toBe(true);
      const base64Part = dataUrl.split(",")[1];
      expect(atob(base64Part)).toBe("stash-image-bytes");
    });
  });
});
