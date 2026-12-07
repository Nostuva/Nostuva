export type PlainFallback = {
  enabled: boolean;
  readText: () => Promise<string>;
};

export async function pasteWithFormatting(
  focus: () => void,
  insertText: (text: string) => void,
  fallback: PlainFallback,
  target: Document = document,
) {
  focus();
  if (target.execCommand("paste")) return "formatted";
  // WebKitGTK refuses script paste; macOS also returns false when the user dismisses its Paste button, so it never falls back.
  if (!fallback.enabled) return "refused";
  const text = await fallback.readText();
  if (!text) return "empty";
  insertText(text);
  return "plain";
}
