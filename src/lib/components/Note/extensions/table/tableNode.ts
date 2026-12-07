import { Table } from "@tiptap/extension-table";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

export const PIN_FIRST_COLUMN_CLASS = "pin-first-column";

const pinKey = new PluginKey<DecorationSet>("tablePinFirstColumn");

function pinDecorations(doc: PMNode) {
  const pinned: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (node.type.spec.tableRole !== "table") return true;
    if (node.attrs.pinFirstColumn) {
      pinned.push(
        Decoration.node(pos, pos + node.nodeSize, {
          class: PIN_FIRST_COLUMN_CLASS,
        }),
      );
    }
    return false;
  });
  return DecorationSet.create(doc, pinned);
}

export const NoteTable = Table.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      pinFirstColumn: {
        default: false,
        parseHTML: element =>
          element.getAttribute("data-pin-first-column") === "true",
        renderHTML: attributes =>
          attributes.pinFirstColumn ? { "data-pin-first-column": "true" } : {},
      },
    };
  },

  addProseMirrorPlugins() {
    return [
      ...(this.parent?.() ?? []),
      new Plugin({
        key: pinKey,
        state: {
          init: (_, state) => pinDecorations(state.doc),
          apply: (tr, pins) => (tr.docChanged ? pinDecorations(tr.doc) : pins),
        },
        props: { decorations: state => pinKey.getState(state) },
      }),
    ];
  },
});
