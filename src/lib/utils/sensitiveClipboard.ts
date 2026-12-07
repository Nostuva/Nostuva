import type { Editor } from "@tiptap/core";
import { onProtectedWipe } from "$lib/utils/protectedMedia";
import { notice } from "$lib/runes/activity.svelte";
import { UNDO_DURATION } from "$lib/activity/model";

interface ClipboardBridge {
  copySensitive(text: string): void;
  clearIfOurs(): void;
}

type TextField = HTMLInputElement | HTMLTextAreaElement;

interface Selected {
  text: string;
  field?: TextField;
  editor?: Editor;
}

function bridge(): ClipboardBridge | undefined {
  return (window as Window & { NostuvaClipboard?: ClipboardBridge })
    .NostuvaClipboard;
}

function isTextField(node: Element | null): node is TextField {
  return (
    node instanceof HTMLTextAreaElement || node instanceof HTMLInputElement
  );
}

function editorOf(node: Element | null): Editor | undefined {
  const root = node?.closest(".ProseMirror") as
    (HTMLElement & { editor?: Editor }) | null | undefined;
  return root?.editor;
}

function selection(): Selected {
  const active = document.activeElement;
  if (isTextField(active)) {
    const { selectionStart: start, selectionEnd: end } = active;
    if (start === null || end === null || end <= start) return { text: "" };
    return { text: active.value.slice(start, end), field: active };
  }
  const anchor = window.getSelection()?.anchorNode;
  const element = anchor instanceof Element ? anchor : anchor?.parentElement;
  const editor = editorOf(element ?? null);
  if (editor && !editor.state.selection.empty) {
    const { view } = editor;
    return {
      text: view.serializeForClipboard(view.state.selection.content()).text,
      editor,
    };
  }
  return { text: window.getSelection()?.toString() ?? "" };
}

function cutOut(selected: Selected) {
  const { field, editor } = selected;
  if (field) {
    const start = field.selectionStart ?? 0;
    field.setRangeText("", start, field.selectionEnd ?? start, "end");
    field.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  editor?.commands.deleteSelection();
}

function handle(event: ClipboardEvent) {
  if (!location.pathname.startsWith("/vault/")) return;
  const native = bridge();
  if (!native) return;
  const selected = selection();
  if (!selected.text) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  native.copySensitive(selected.text);
  copiedSensitive = true;
  warnAboutKeyboardOnce();
  if (event.type === "cut") cutOut(selected);
}

let copiedSensitive = false;
let keyboardWarned = false;

function warnAboutKeyboardOnce() {
  if (keyboardWarned) return;
  keyboardWarned = true;
  notice.note("Copied. Your keyboard may keep its own copy.", UNDO_DURATION);
}

function clearSensitiveCopy() {
  if (!copiedSensitive) return;
  copiedSensitive = false;
  bridge()?.clearIfOurs();
}

function clearAfterPaste() {
  if (copiedSensitive) setTimeout(clearSensitiveCopy, 0);
}

onProtectedWipe(() => {
  clearSensitiveCopy();
  keyboardWarned = false;
});

export function installSensitiveClipboard(): () => void {
  document.addEventListener("copy", handle, true);
  document.addEventListener("cut", handle, true);
  document.addEventListener("paste", clearAfterPaste, true);
  return () => {
    document.removeEventListener("paste", clearAfterPaste, true);
    document.removeEventListener("copy", handle, true);
    document.removeEventListener("cut", handle, true);
  };
}
