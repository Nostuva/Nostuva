import type { ChainedCommands, Editor } from "@tiptap/core";
import type { Mark, Node as ProseMirrorNode } from "@tiptap/pm/model";
import { Selection, type Transaction } from "@tiptap/pm/state";
import type { Step } from "@tiptap/pm/transform";
import { noteChrome } from "../noteChrome.svelte";

const PREVIEW_META = "numberPreview";

interface Recorded {
  step: Step;
  before: ProseMirrorNode;
}

export function createEditPreview() {
  let editor: Editor | null = null;
  let selection: Selection | null = null;
  let storedMarks: readonly Mark[] | null = null;
  let recorded: Recorded[] = [];
  let reverting = false;

  function followForeignEdit(transaction: Transaction) {
    recorded = recorded.flatMap(({ step, before }) => {
      const moved = step.map(transaction.mapping);
      return moved ? [{ step: moved, before }] : [];
    });
    if (selection)
      selection = selection.map(transaction.doc, transaction.mapping);
  }

  function record({ transaction }: { transaction: Transaction }) {
    if (!transaction.getMeta(PREVIEW_META)) {
      if (transaction.docChanged && !reverting) followForeignEdit(transaction);
      return;
    }
    transaction.steps.forEach((step, index) =>
      recorded.push({ step, before: transaction.docs[index] }),
    );
  }

  function revert(target: Editor) {
    if (recorded.length === 0 && !selection) return;
    const tr = target.state.tr;
    for (let index = recorded.length - 1; index >= 0; index -= 1) {
      tr.step(recorded[index].step.invert(recorded[index].before));
    }
    if (selection) {
      tr.setSelection(Selection.fromJSON(tr.doc, selection.toJSON()));
    }
    tr.setStoredMarks(storedMarks);
    tr.setMeta("addToHistory", false);
    recorded = [];
    reverting = true;
    target.view.dispatch(tr);
    reverting = false;
  }

  function show(command: (chain: ChainedCommands) => ChainedCommands) {
    const current = noteChrome.editor;
    if (!current || current.isDestroyed) return;
    if (!editor) {
      editor = current;
      selection = current.state.selection;
      storedMarks = current.state.storedMarks;
      editor.on("transaction", record);
    } else {
      revert(editor);
    }
    command(editor.chain())
      .setMeta(PREVIEW_META, true)
      .setMeta("addToHistory", false)
      .run();
  }

  function clear() {
    if (!editor) return;
    const target = editor;
    target.off("transaction", record);
    if (!target.isDestroyed) revert(target);
    editor = null;
    selection = null;
    storedMarks = null;
    recorded = [];
  }

  return { show, clear };
}
