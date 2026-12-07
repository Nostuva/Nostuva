import { Plugin, PluginKey, type EditorState } from "@tiptap/pm/state";
import type { Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { flattenedContent } from "./commands";
import { COLUMNS_NODE, locateColumns } from "./context";
import { equalWidths, normalizeWidths, sameWidths } from "./widths";

const normalizerKey = new PluginKey("columnsNormalizer");
const activeKey = new PluginKey("columnsActive");

export function normalizeColumns(state: EditorState): Transaction | null {
  const columnsType = state.schema.nodes[COLUMNS_NODE];
  if (!columnsType) return null;

  const misplaced: number[] = [];
  const refits: { pos: number; widths: number[] }[] = [];
  state.doc.descendants((node, pos, parent) => {
    if (node.type !== columnsType) return true;
    if (parent !== state.doc) {
      misplaced.push(pos);
      return true;
    }
    const current = node.attrs.widths as number[];
    const normalized = normalizeWidths(current, node.childCount);
    const widths = normalized ?? equalWidths(node.childCount);
    if (!normalized || !sameWidths(widths, current)) {
      refits.push({ pos, widths });
    }
    return true;
  });

  const lastNode = state.doc.lastChild;
  const needsTrailingParagraph = lastNode?.type === columnsType;
  if (
    misplaced.length === 0 &&
    refits.length === 0 &&
    !needsTrailingParagraph
  ) {
    return null;
  }

  const tr = state.tr;
  for (const { pos, widths } of refits) {
    tr.setNodeMarkup(pos, undefined, {
      ...tr.doc.nodeAt(pos)!.attrs,
      widths,
    });
  }
  for (const pos of [...misplaced].reverse()) {
    const node = tr.doc.nodeAt(pos);
    if (node?.type !== columnsType) continue;
    const $pos = tr.doc.resolve(pos);
    const content = flattenedContent(node);
    if ($pos.parent.canReplace($pos.index(), $pos.index() + 1, content)) {
      tr.replaceWith(pos, pos + node.nodeSize, content);
    }
  }
  if (tr.doc.lastChild?.type === columnsType) {
    const paragraph = state.schema.nodes.paragraph;
    tr.insert(tr.doc.content.size, paragraph.create());
  }
  return tr.docChanged ? tr : null;
}

export function createColumnsNormalizer(): Plugin {
  return new Plugin({
    key: normalizerKey,
    appendTransaction(transactions, _before, after) {
      if (!transactions.some(transaction => transaction.docChanged)) {
        return null;
      }
      return normalizeColumns(after);
    },
  });
}

export function createColumnsActivePlugin(): Plugin {
  return new Plugin({
    key: activeKey,
    props: {
      decorations(state) {
        const location = locateColumns(state);
        if (!location) return null;
        return DecorationSet.create(state.doc, [
          Decoration.node(location.pos, location.pos + location.node.nodeSize, {
            class: "is-active",
          }),
        ]);
      },
    },
  });
}
