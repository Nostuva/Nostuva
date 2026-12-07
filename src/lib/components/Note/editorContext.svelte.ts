import type { Editor } from "@tiptap/core";
import {
  describeEditorContext,
  sameEditorContext,
  type EditorContext,
  type EditorContextKind,
  type TableCellContext,
} from "./editorContextState";

export type { EditorContext, EditorContextKind, TableCellContext };

export function createEditorContext(editor: Editor) {
  let current = $state<EditorContext>(describeEditorContext(editor.state));

  function refresh() {
    const next = describeEditorContext(editor.state);
    if (!sameEditorContext(current, next)) current = next;
  }

  editor.on("transaction", refresh);

  return {
    get kind() {
      return current.kind;
    },
    get selection() {
      return current.selection;
    },
    get marks() {
      return current.marks;
    },
    get lineAttrs() {
      return current.lineAttrs;
    },
    get listDepth() {
      return current.listDepth;
    },
    get tableCell() {
      return current.tableCell;
    },
    destroy() {
      editor.off("transaction", refresh);
    },
  };
}
