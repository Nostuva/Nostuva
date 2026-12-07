import type { Editor } from "@tiptap/core";
import { describeDock, sameDock, type DockContext } from "./dockContext";

export function createDockContext(editor: Editor) {
  let current = $state.raw<DockContext>(describeDock(editor));

  function refresh() {
    if (editor.isDestroyed) return;
    const next = describeDock(editor);
    if (!sameDock(current, next)) current = next;
  }

  editor.on("transaction", refresh);
  editor.on("focus", refresh);
  editor.on("blur", refresh);

  return {
    get current() {
      return current;
    },
    destroy() {
      editor.off("transaction", refresh);
      editor.off("focus", refresh);
      editor.off("blur", refresh);
    },
  };
}
