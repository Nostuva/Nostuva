import { Fragment, type Node as ProseMirrorNode } from "@tiptap/pm/model";
import {
  NodeSelection,
  Selection,
  TextSelection,
  type EditorState,
  type Transaction,
} from "@tiptap/pm/state";
import {
  COLUMN_NODE,
  COLUMNS_NODE,
  columnOffset,
  locateColumns,
} from "./context";
import {
  MAX_COLUMNS,
  MIN_COLUMNS,
  equalWidths,
  isValidColumnCount,
  normalizeWidths,
  resizeColumn,
  sameWidths,
  widthsAfterAdding,
  widthsAfterRemoving,
} from "./widths";

export type ColumnsCommand = (
  state: EditorState,
  dispatch?: (tr: Transaction) => void,
) => boolean;

const TAB_OWNERS = new Set([
  "listItem",
  "taskItem",
  "tableCell",
  "tableHeader",
  "codeBlock",
]);

function selectionStartingAt(tr: Transaction, pos: number): Selection {
  return Selection.near(tr.doc.resolve(pos), 1);
}

function isEmptyTopLevelParagraph(state: EditorState): boolean {
  const { $from, empty } = state.selection;
  return (
    empty &&
    $from.depth === 1 &&
    $from.parent.type.name === "paragraph" &&
    $from.parent.content.size === 0
  );
}

function isTable(node: ProseMirrorNode): boolean {
  return node.type.name === "table";
}

function insertEmptyColumns(
  count: number,
  from: number,
  to: number,
): ColumnsCommand {
  return (state, dispatch) => {
    const columnsType = state.schema.nodes[COLUMNS_NODE];
    const columnType = state.schema.nodes[COLUMN_NODE];
    const columns = columnsType.createChecked(
      { widths: equalWidths(count) },
      Array.from({ length: count }, () => columnType.createAndFill()!),
    );
    if (dispatch) {
      const tr = state.tr.replaceWith(from, to, columns);
      tr.setSelection(selectionStartingAt(tr, from + 1));
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

export function insertColumns(count: number): ColumnsCommand {
  return (state, dispatch) => {
    if (!isValidColumnCount(count)) return false;
    const columnsType = state.schema.nodes[COLUMNS_NODE];
    const columnType = state.schema.nodes[COLUMN_NODE];
    if (!columnsType || !columnType) return false;
    if (locateColumns(state)) return false;

    const { $from, $to } = state.selection;
    if (isEmptyTopLevelParagraph(state)) {
      return insertEmptyColumns(
        count,
        $from.before(1),
        $from.after(1),
      )(state, dispatch);
    }

    const from = $from.depth > 0 ? $from.before(1) : state.selection.from;
    const to = $to.depth > 0 ? $to.after(1) : state.selection.to;
    const blocks = state.doc.slice(from, to).content;
    const onlyTable = blocks.childCount === 1 && isTable(blocks.child(0));
    if (blocks.childCount === 0 || onlyTable) {
      return insertEmptyColumns(count, to, to)(state, dispatch);
    }

    if (dispatch) {
      const first = columnType.createChecked(null, blocks);
      const empties = Array.from({ length: count - 1 }, () =>
        columnType.createAndFill()!,
      );
      const columns = columnsType.createChecked(
        { widths: equalWidths(count) },
        [first, ...empties],
      );
      const tr = state.tr.replaceWith(from, to, columns);
      tr.setSelection(selectionStartingAt(tr, from + 1 + first.nodeSize + 1));
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

export function addColumn(side: "before" | "after"): ColumnsCommand {
  return (state, dispatch) => {
    const location = locateColumns(state);
    if (!location) return false;
    const count = location.node.childCount;
    if (count >= MAX_COLUMNS) return false;
    const columnType = state.schema.nodes[COLUMN_NODE];
    const anchor = location.columnIndex < 0 ? count - 1 : location.columnIndex;
    const insertIndex = side === "before" ? anchor : anchor + 1;
    const insertPos =
      location.pos + 1 + columnOffset(location.node, insertIndex);

    if (dispatch) {
      const tr = state.tr.setNodeMarkup(location.pos, undefined, {
        ...location.node.attrs,
        widths: widthsAfterAdding(location.node.attrs.widths, insertIndex),
      });
      tr.insert(insertPos, columnType.createAndFill()!);
      tr.setSelection(selectionStartingAt(tr, insertPos + 1));
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

function isBlankColumn(column: ProseMirrorNode): boolean {
  if (column.childCount !== 1) return false;
  const only = column.child(0);
  return only.type.name === "paragraph" && only.content.size === 0;
}

export function removeColumn(): ColumnsCommand {
  return (state, dispatch) => {
    const location = locateColumns(state);
    if (!location || location.columnIndex < 0) return false;
    const { node, pos, columnIndex } = location;
    const neighbourIndex = columnIndex === 0 ? 1 : columnIndex - 1;
    const removed = node.child(columnIndex);
    const neighbour = node.child(neighbourIndex);
    const carried = isBlankColumn(removed) ? Fragment.empty : removed.content;
    const carriedToStart = neighbourIndex > columnIndex;

    if (dispatch) {
      const tr = state.tr;
      if (node.childCount <= MIN_COLUMNS) {
        tr.replaceWith(
          pos,
          pos + node.nodeSize,
          carriedToStart
            ? carried.append(neighbour.content)
            : neighbour.content.append(carried),
        );
        tr.setSelection(selectionStartingAt(tr, pos));
      } else {
        const removedPos = pos + 1 + columnOffset(node, columnIndex);
        const neighbourStart = pos + 1 + columnOffset(node, neighbourIndex) + 1;
        const neighbourEnd = neighbourStart + neighbour.content.size;
        if (carriedToStart) {
          tr.delete(removedPos, removedPos + removed.nodeSize);
          tr.insert(tr.mapping.map(neighbourStart), carried);
        } else {
          tr.insert(neighbourEnd, carried);
          const shifted = tr.mapping.map(removedPos);
          tr.delete(shifted, shifted + removed.nodeSize);
        }
        tr.setNodeMarkup(pos, undefined, {
          ...node.attrs,
          widths: widthsAfterRemoving(node.attrs.widths, columnIndex),
        });
        const survivor = Math.max(columnIndex - 1, 0);
        tr.setSelection(
          selectionStartingAt(
            tr,
            pos + 2 + columnOffset(tr.doc.nodeAt(pos)!, survivor),
          ),
        );
      }
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

export function setColumnWidth(index: number, percent: number): ColumnsCommand {
  return (state, dispatch) => {
    const location = locateColumns(state);
    if (!location || !Number.isFinite(percent)) return false;
    const widths = location.node.attrs.widths as number[];
    if (index < 0 || index >= widths.length) return false;
    const resized = resizeColumn(widths, index, percent);
    if (!sameWidths(resized, widths)) {
      dispatch?.(widthsTransaction(state, location.pos, resized));
    }
    return true;
  };
}

export function setColumnWidths(widths: readonly number[]): ColumnsCommand {
  return (state, dispatch) => {
    const location = locateColumns(state);
    if (!location) return false;
    const normalized = normalizeWidths(widths, location.node.childCount);
    if (!normalized) return false;
    if (!sameWidths(normalized, location.node.attrs.widths)) {
      dispatch?.(widthsTransaction(state, location.pos, normalized));
    }
    return true;
  };
}

export function widthsTransaction(
  state: EditorState,
  pos: number,
  widths: number[],
): Transaction {
  const node = state.doc.nodeAt(pos)!;
  return state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, widths });
}

export function flattenedContent(columns: ProseMirrorNode): Fragment {
  let content = Fragment.empty;
  columns.forEach(column => {
    content = content.append(column.content);
  });
  return content;
}

function positionAfterUnwrap(
  columns: ProseMirrorNode,
  columnsPos: number,
  position: number,
): number | null {
  let preceding = 0;
  for (let index = 0; index < columns.childCount; index += 1) {
    const column = columns.child(index);
    const contentStart = columnsPos + 1 + columnOffset(columns, index) + 1;
    const contentEnd = contentStart + column.content.size;
    if (position >= contentStart && position <= contentEnd) {
      return columnsPos + preceding + (position - contentStart);
    }
    preceding += column.content.size;
  }
  return null;
}

export function unwrapColumns(): ColumnsCommand {
  return (state, dispatch) => {
    const location = locateColumns(state);
    if (!location) return false;
    const { node, pos } = location;

    if (dispatch) {
      const { selection } = state;
      const tr = state.tr.replaceWith(
        pos,
        pos + node.nodeSize,
        flattenedContent(node),
      );
      const anchor = positionAfterUnwrap(node, pos, selection.anchor);
      const head = positionAfterUnwrap(node, pos, selection.head);
      if (
        selection instanceof TextSelection &&
        anchor !== null &&
        head !== null
      ) {
        tr.setSelection(TextSelection.create(tr.doc, anchor, head));
      } else {
        tr.setSelection(selectionStartingAt(tr, pos));
      }
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

function ownsTab(state: EditorState, columnDepth: number): boolean {
  const { $from } = state.selection;
  for (let depth = $from.depth; depth > columnDepth + 1; depth -= 1) {
    if (TAB_OWNERS.has($from.node(depth).type.name)) return true;
  }
  return false;
}

function caretAtColumnEdge(
  state: EditorState,
  columnStart: number,
  columnEnd: number,
  edge: "start" | "end",
): boolean {
  const { selection } = state;
  if (selection instanceof NodeSelection) {
    return edge === "start"
      ? selection.from === columnStart
      : selection.to === columnEnd;
  }
  if (!selection.empty) return false;
  const reachable =
    edge === "start"
      ? Selection.findFrom(state.doc.resolve(columnStart), 1, true)
      : Selection.findFrom(state.doc.resolve(columnEnd), -1, true);
  return reachable !== null && reachable.from === selection.from;
}

function moveToColumn(
  state: EditorState,
  dispatch: ((tr: Transaction) => void) | undefined,
  direction: 1 | -1,
  atEdgeOnly = true,
): boolean {
  const location = locateColumns(state);
  if (!location || location.columnIndex < 0) return false;
  const { node, pos, depth, columnIndex } = location;
  const targetIndex = columnIndex + direction;
  if (targetIndex < 0 || targetIndex >= node.childCount) return false;
  if (atEdgeOnly && ownsTab(state, depth)) return false;

  const columnPos = pos + 1 + columnOffset(node, columnIndex);
  const column = node.child(columnIndex);
  const columnStart = columnPos + 1;
  const columnEnd = columnPos + column.nodeSize - 1;
  const edge = direction === 1 ? "end" : "start";
  if (atEdgeOnly && !caretAtColumnEdge(state, columnStart, columnEnd, edge)) {
    return false;
  }

  if (dispatch) {
    const targetPos = pos + 1 + columnOffset(node, targetIndex);
    const target = node.child(targetIndex);
    const targetStart = targetPos + 1;
    const targetEnd = targetPos + target.nodeSize - 1;
    const landing =
      direction === 1
        ? Selection.findFrom(state.doc.resolve(targetStart), 1, false)
        : Selection.findFrom(state.doc.resolve(targetEnd), -1, false);
    const inside =
      landing && landing.from >= targetStart && landing.to <= targetEnd;
    dispatch(
      state.tr
        .setSelection(
          inside ? landing : TextSelection.create(state.doc, targetStart),
        )
        .scrollIntoView(),
    );
  }
  return true;
}

export const moveToNextColumn: ColumnsCommand = (state, dispatch) =>
  moveToColumn(state, dispatch, 1);

export const moveToPreviousColumn: ColumnsCommand = (state, dispatch) =>
  moveToColumn(state, dispatch, -1);

export function goToColumn(direction: 1 | -1): ColumnsCommand {
  return (state, dispatch) => moveToColumn(state, dispatch, direction, false);
}
