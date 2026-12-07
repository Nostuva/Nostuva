import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import { NodeSelection, type EditorState } from "@tiptap/pm/state";

export const COLUMNS_NODE = "columns";
export const COLUMN_NODE = "column";

export interface ColumnsLocation {
  pos: number;
  depth: number;
  node: ProseMirrorNode;
  columnIndex: number;
}

export interface ColumnsContext {
  index: number;
  count: number;
  widths: number[];
}

export function locateColumns(state: EditorState): ColumnsLocation | null {
  const { selection } = state;
  if (
    selection instanceof NodeSelection &&
    selection.node.type.name === COLUMNS_NODE
  ) {
    return {
      pos: selection.from,
      depth: selection.$from.depth + 1,
      node: selection.node,
      columnIndex: -1,
    };
  }

  const { $from } = selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    const node = $from.node(depth);
    if (node.type.name !== COLUMNS_NODE) continue;
    return {
      pos: $from.before(depth),
      depth,
      node,
      columnIndex: Math.min($from.index(depth), node.childCount - 1),
    };
  }
  return null;
}

export function columnsContext(state: EditorState): ColumnsContext | null {
  const location = locateColumns(state);
  if (!location) return null;
  return {
    index: location.columnIndex,
    count: location.node.childCount,
    widths: [...(location.node.attrs.widths as number[])],
  };
}

export function columnOffset(columns: ProseMirrorNode, index: number): number {
  let offset = 0;
  for (let position = 0; position < index; position += 1) {
    offset += columns.child(position).nodeSize;
  }
  return offset;
}
