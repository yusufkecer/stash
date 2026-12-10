import { isMacOS } from "@/lib/platform";

export function blobToDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

const UNIVERSAL_IMAGE_EXTENSIONS = new Set([
  "png",
  "jpg",
  "jpeg",
  "webp",
  "gif",
]);

const MACOS_IMAGE_EXTENSIONS = new Set(["tiff", "tif", "heic", "heif"]);

export function isImageFilename(name: string): boolean {
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return false;
  const ext = name.slice(dot + 1).toLowerCase();
  if (UNIVERSAL_IMAGE_EXTENSIONS.has(ext)) return true;
  return isMacOS() && MACOS_IMAGE_EXTENSIONS.has(ext);
}

/**
 * Conservative heuristic to detect pasted multi-line code snippets
 * without accidentally converting normal paragraphs into code blocks.
 */
export function looksLikeCode(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed.includes("\n")) return false;
  const lines = trimmed.split(/\r?\n/);
  if (lines.length < 2) return false;

  let score = 0;

  if (
    /\b(function|const|let|var|import|export|return|class|interface|type|async|await|fn|struct|impl|pub|def|elif|SELECT|INSERT|UPDATE|CREATE TABLE)\b/.test(
      trimmed
    )
  ) {
    score += 2;
  }

  if (/\b(SELECT|INSERT|UPDATE|DELETE)\b[\s\S]+\b(FROM|INTO|SET|WHERE)\b/i.test(trimmed)) {
    score += 2;
  }

  if (/[{};]/.test(trimmed) && (trimmed.includes("=>") || trimmed.includes("::") || trimmed.includes("()"))) {
    score += 2;
  }

  const indentedLines = lines.filter((l) => /^(\s{2,}|\t+)\S/.test(l)).length;
  if (indentedLines >= 2) {
    score += 1;
  }

  const codePunctuationLines = lines.filter((l) =>
    /[;{}()=<>[\]]\s*$/.test(l.trim())
  ).length;
  if (codePunctuationLines >= 2) {
    score += 2;
  }

  return score >= 3;
}
