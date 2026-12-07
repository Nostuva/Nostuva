import { Extension } from "@tiptap/core";
import { Plugin, TextSelection } from "@tiptap/pm/state";

const TEXT_TAILS = new Set([
  "paragraph",
  "heading",
  "bulletList",
  "orderedList",
  "taskList",
  "blockquote",
]);

export function needsParagraphBelow(lastBlockType: string | undefined) {
  return lastBlockType !== undefined && !TEXT_TAILS.has(lastBlockType);
}

export const ClickBelow = Extension.create({
  name: "clickBelow",

  addProseMirrorPlugins() {
    return [
      new Plugin({
        props: {
          handleClick(view, _pos, event) {
            if (!view.editable || event.target !== view.dom) return false;
            const lastBox = view.dom.lastElementChild?.getBoundingClientRect();
            if (!lastBox || event.clientY <= lastBox.bottom) return false;
            const { state } = view;
            if (!needsParagraphBelow(state.doc.lastChild?.type.name))
              return false;
            const paragraph = state.schema.nodes.paragraph.create();
            const end = state.doc.content.size;
            const tr = state.tr.insert(end, paragraph);
            tr.setSelection(TextSelection.create(tr.doc, end + 1));
            view.dispatch(tr.scrollIntoView());
            view.focus();
            return true;
          },
        },
      }),
    ];
  },
});
