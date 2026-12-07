import { flushSync } from "svelte";

const BULLET = "•";

export interface PasswordInputEdit {
  text: string;
  caret: number;
}

export function passwordMask(draft: string): string {
  return BULLET.repeat(Array.from(draft).length);
}

function characterOffset(value: string, offset: number | null): number {
  return Array.from(value.slice(0, offset ?? value.length)).length;
}

export function interceptPasswordInsertion(
  event: InputEvent | ClipboardEvent,
  draft: string,
  detectsPassword: (text: string) => boolean,
): PasswordInputEdit | null {
  if (event.defaultPrevented || !event.cancelable) return null;
  const data =
    "clipboardData" in event
      ? event.clipboardData?.getData("text/plain")
      : (event.data ?? event.dataTransfer?.getData("text/plain"));
  if (!data) return null;
  const input = event.currentTarget as HTMLInputElement;
  const start = characterOffset(input.value, input.selectionStart);
  const end = characterOffset(input.value, input.selectionEnd);
  const previous = Array.from(draft || input.value);
  const inserted = Array.from(data.replace(/[\r\n]/g, ""));
  const text = [
    ...previous.slice(0, start),
    ...inserted,
    ...previous.slice(end),
  ].join("");
  if (!draft && !detectsPassword(text)) return null;
  event.preventDefault();
  return { text, caret: start + inserted.length };
}

export function readPasswordInput(
  input: HTMLInputElement,
  draft: string,
  data?: string | null,
): PasswordInputEdit {
  const { value } = input;
  const caret = characterOffset(value, input.selectionEnd);
  if (!draft) return { text: value, caret };

  const visible = Array.from(value);
  const previous = Array.from(draft);
  let start = 0;
  while (start < caret && visible[start] === BULLET) start++;
  if (data) {
    const insertionStart = caret - Array.from(data).length;
    if (
      insertionStart >= 0 &&
      visible.slice(insertionStart, caret).join("") === data
    )
      start = Math.min(start, insertionStart);
  }
  const suffix = visible.slice(caret);
  const end = previous.length - suffix.length;
  if (end < start || suffix.some(character => character !== BULLET))
    return { text: value, caret };
  return {
    text: [
      ...previous.slice(0, start),
      ...visible.slice(start, caret),
      ...previous.slice(end),
    ].join(""),
    caret,
  };
}

export function syncPasswordInput(
  input: HTMLInputElement,
  edit: PasswordInputEdit,
  previousDraft: string,
  draft: string,
  normalValue: string,
) {
  if (!previousDraft && !draft) return;
  const value = draft ? passwordMask(draft) : normalValue;
  if (input.value !== value) input.value = value;
  if (draft && input.type !== "password") input.type = "password";
  if (Boolean(previousDraft) !== Boolean(draft)) flushSync();
  if (!draft) return;
  const offset = Array.from(edit.text).length - value.length;
  const caret = Math.max(0, edit.caret - offset);
  input.setSelectionRange(caret, caret);
}
