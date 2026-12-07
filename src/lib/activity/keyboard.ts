export function isNoticeUndoShortcut(
  event: Pick<
    KeyboardEvent,
    "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey" | "defaultPrevented"
  >,
  editing: boolean,
) {
  return (
    !editing &&
    !event.defaultPrevented &&
    !event.shiftKey &&
    !event.altKey &&
    (event.metaKey || event.ctrlKey) &&
    event.key.toLowerCase() === "z"
  );
}
