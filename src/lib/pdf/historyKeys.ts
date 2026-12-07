export type HistoryShortcut = "undo" | "redo";

export const TEXT_ENTRY =
  "textarea, select, input:not([type=range]), [contenteditable=true], [role=textbox]";

export const OTHER_LAYER = '[role="dialog"], [data-shape-color-popup]';

export function historyShortcut(
  event: Pick<
    KeyboardEvent,
    "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey" | "defaultPrevented"
  >,
  editing: boolean,
): HistoryShortcut | null {
  if (editing || event.defaultPrevented || event.altKey) return null;
  const key = event.key.toLowerCase();
  if (key === "z" && (event.ctrlKey || event.metaKey))
    return event.shiftKey ? "redo" : "undo";
  if (key === "y" && event.ctrlKey && !event.metaKey && !event.shiftKey)
    return "redo";
  return null;
}
