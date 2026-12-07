const OPEN_FREE_TEXT = '.freeTextEditor [contenteditable="true"]';

export function commitOpenFreeText(root: ParentNode | null | undefined) {
  const open = [...(root?.querySelectorAll(OPEN_FREE_TEXT) ?? [])];
  for (const field of open) {
    field.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", code: "Escape" }),
    );
  }
  return open.length;
}

export function hasUnfinishedFreeText(root: ParentNode | null | undefined) {
  return [...(root?.querySelectorAll(OPEN_FREE_TEXT) ?? [])].some(
    field => (field.textContent ?? "").trim() !== "",
  );
}
