import { Extension } from "@tiptap/core";
import type { EditorState, Transaction } from "@tiptap/pm/state";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    clearFormatting: {
      clearFormatting: () => ReturnType;
    };
  }
}

const KEPT_MARKS = new Set(["link"]);
const LINE_ATTRIBUTES = ["textAlign"] as const;

export function clearFormattingTransaction(
  state: EditorState,
): Transaction | null {
  const { selection, schema } = state;
  const tr = state.tr;
  const clearedMarks = Object.values(schema.marks).filter(
    markType => !KEPT_MARKS.has(markType.name),
  );

  if (selection.empty) {
    const kept = (state.storedMarks ?? selection.$from.marks()).filter(mark =>
      KEPT_MARKS.has(mark.type.name),
    );
    tr.setStoredMarks(kept);
  }

  for (const range of selection.ranges) {
    const from = range.$from.pos;
    const to = range.$to.pos;
    for (const markType of clearedMarks) tr.removeMark(from, to, markType);
    state.doc.nodesBetween(from, to, (node, position) => {
      if (!node.isTextblock) return true;
      const reset = LINE_ATTRIBUTES.filter(
        name => name in node.attrs && node.attrs[name] != null,
      );
      if (reset.length === 0) return false;
      tr.setNodeMarkup(position, undefined, {
        ...node.attrs,
        ...Object.fromEntries(reset.map(name => [name, null])),
      });
      return false;
    });
  }

  return tr.steps.length > 0 || selection.empty ? tr : null;
}

export const ClearFormatting = Extension.create({
  name: "clearFormatting",

  addCommands() {
    return {
      clearFormatting:
        () =>
        ({ state, dispatch }) => {
          const tr = clearFormattingTransaction(state);
          if (!tr) return false;
          if (dispatch) dispatch(tr);
          return true;
        },
    };
  },

  addKeyboardShortcuts() {
    return {
      "Mod-\\": () => this.editor.commands.clearFormatting(),
    };
  },
});
