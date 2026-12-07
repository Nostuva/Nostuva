import type { Mark, Node as ProseMirrorNode } from "@tiptap/pm/model";
import { NodeSelection, type EditorState } from "@tiptap/pm/state";
import { columnsContext } from "./extensions/columns/context";

export type EditorContextKind =
  "text" | "list" | "task" | "table" | "image" | "code" | "link" | "columns";

export interface TableCellContext {
  row: number;
  col: number;
  rows: number;
  cols: number;
}

export interface EditorContext {
  kind: EditorContextKind;
  selection: boolean;
  marks: Record<string, Record<string, unknown>>;
  lineAttrs: Record<string, unknown>;
  listDepth?: number;
  tableCell?: TableCellContext;
}

const KIND_BY_NODE: Record<string, EditorContextKind> = {
  image: "image",
  codeBlock: "code",
  table: "table",
  taskItem: "task",
  listItem: "list",
};

const LIST_NODES = new Set(["listItem", "taskItem"]);
const CELL_NODES = new Set(["tableCell", "tableHeader"]);

function marksOnEveryText(state: EditorState): readonly Mark[] {
  const { selection, doc } = state;
  if (selection.empty) return state.storedMarks ?? selection.$from.marks();
  let common: Mark[] | null = null;
  doc.nodesBetween(selection.from, selection.to, node => {
    if (!node.isText) return true;
    common =
      common === null
        ? [...node.marks]
        : common.filter(mark => node.marks.some(other => other.eq(mark)));
    return false;
  });
  return common ?? [];
}

function marksRecord(marks: readonly Mark[]): EditorContext["marks"] {
  return Object.fromEntries(marks.map(mark => [mark.type.name, mark.attrs]));
}

function selectedNode(state: EditorState): ProseMirrorNode | null {
  return state.selection instanceof NodeSelection ? state.selection.node : null;
}

function kindOf(
  state: EditorState,
  marks: EditorContext["marks"],
): EditorContextKind {
  const node = selectedNode(state);
  if (node) {
    return (
      KIND_BY_NODE[node.type.name] ??
      (columnsContext(state) ? "columns" : "text")
    );
  }

  const { $from } = state.selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    const name = $from.node(depth).type.name;
    if (name === "codeBlock") return "code";
    if (marks.link) return "link";
    const kind = KIND_BY_NODE[name];
    if (kind) return kind;
    if (CELL_NODES.has(name)) return "table";
  }
  if (marks.link) return "link";
  return columnsContext(state) ? "columns" : "text";
}

function listDepthOf(state: EditorState): number | undefined {
  const { $from } = state.selection;
  let depth = 0;
  for (let level = $from.depth; level > 0; level -= 1) {
    if (LIST_NODES.has($from.node(level).type.name)) depth += 1;
  }
  return depth > 0 ? depth : undefined;
}

function tableCellOf(state: EditorState): TableCellContext | undefined {
  const { $from } = state.selection;
  for (let depth = $from.depth; depth > 1; depth -= 1) {
    if (!CELL_NODES.has($from.node(depth).type.name)) continue;
    const table = $from.node(depth - 2);
    if (table.type.name !== "table") return undefined;
    const row = $from.node(depth - 1);
    return {
      row: $from.index(depth - 2),
      col: $from.index(depth - 1),
      rows: table.childCount,
      cols: row.childCount,
    };
  }
  return undefined;
}

function lineAttrsOf(state: EditorState): Record<string, unknown> {
  const { parent } = state.selection.$from;
  return parent.isTextblock ? { ...parent.attrs } : {};
}

export function describeEditorContext(state: EditorState): EditorContext {
  const marks = marksRecord(marksOnEveryText(state));
  const context: EditorContext = {
    kind: kindOf(state, marks),
    selection: !state.selection.empty,
    marks,
    lineAttrs: lineAttrsOf(state),
  };
  const listDepth = listDepthOf(state);
  if (listDepth !== undefined) context.listDepth = listDepth;
  const tableCell = tableCellOf(state);
  if (tableCell) context.tableCell = tableCell;
  return context;
}

export function sameEditorContext(a: EditorContext, b: EditorContext): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
