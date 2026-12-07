import type { Editor } from "@tiptap/core";

const PAGE_SCROLLER = ".note-scroll";

export function caretIsInView(editor: Editor): boolean {
  const { view } = editor;
  const caret = view.coordsAtPos(view.state.selection.head);
  const scroller = view.dom.closest<HTMLElement>(PAGE_SCROLLER);
  const box = scroller?.getBoundingClientRect();
  const top = box?.top ?? 0;
  const bottom = box?.bottom ?? window.innerHeight;
  return caret.bottom > top && caret.top < bottom;
}

export function returnFocusToEditor(editor: Editor | null, hadFocus: boolean) {
  if (!hadFocus || !editor || editor.isDestroyed || editor.isFocused) return;
  if (!caretIsInView(editor)) return;
  editor.view.dom.focus({ preventScroll: true });
}
