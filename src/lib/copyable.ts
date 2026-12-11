/**
 * What a secret value turns into wherever it is shown or derived outside the editor: the
 * stored plain text (and so search and export), the Hub preview and "Copy Content". Always
 * the same length, so it does not give away how long the value is. Mirrors `SECRET_MASK`
 * in `src-tauri/src/markdown.rs`.
 */
export const SECRET_MASK = "••••••";

/** True for the attributes of a `<span data-type="copyable" data-secret="true">` tag. */
export function isSecretSpanAttrs(attrs: string): boolean {
  return (
    /\bdata-type\s*=\s*["']copyable["']/i.test(attrs) &&
    /\bdata-secret\s*=\s*["']true["']/i.test(attrs)
  );
}
