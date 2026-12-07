import type { Editor } from "@tiptap/core";
import { NodeSelection } from "@tiptap/pm/state";
import { columnsContext } from "../extensions/columns";
import {
  describeEditorContext,
  type EditorContext,
  type EditorContextKind,
} from "../editorContextState";
import type { TextAlignment } from "../extensions/textStyle";
import { describeListActions, type ListActions } from "./commands";

export type DockLayer = "rest" | "context" | "selection";

export type ListKind = "bullet" | "ordered" | "task";

export interface DockContext {
  layer: DockLayer;
  kinds: EditorContextKind[];
  marks: {
    bold: boolean;
    italic: boolean;
    underline: boolean;
    strike: boolean;
    code: boolean;
    link: boolean;
    veil: boolean;
    subscript: boolean;
    superscript: boolean;
    highlight: boolean;
    color: string | null;
    fontSize: string | null;
    highlightColor: string | null;
  };
  align: TextAlignment;
  headingLevel: number | null;
  listKind: ListKind | null;
  listActions: ListActions;
  table: { headerRow: boolean } | null;
  columns: { count: number; widths: number[]; index: number } | null;
  image: { inColumns: boolean } | null;
  codeLanguage: string | null;
  linkHref: string | null;
  canUndo: boolean;
  canRedo: boolean;
  empty: boolean;
}

const LIST_CONTAINERS: Record<string, ListKind> = {
  bulletList: "bullet",
  orderedList: "ordered",
  taskList: "task",
};

const ALIGNMENTS: readonly TextAlignment[] = [
  "left",
  "center",
  "right",
  "justify",
];

function stringAttr(value: unknown): string | null {
  return typeof value === "string" && value ? value : null;
}

function ancestorNames(editor: Editor): string[] {
  const { $from } = editor.state.selection;
  const names: string[] = [];
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    names.push($from.node(depth).type.name);
  }
  return names;
}

function innermostList(names: readonly string[]): ListKind | null {
  for (const name of names) {
    if (name in LIST_CONTAINERS) return LIST_CONTAINERS[name];
  }
  return null;
}

function contextKinds(
  base: EditorContext,
  names: readonly string[],
  linked: boolean,
): EditorContextKind[] {
  const kinds: EditorContextKind[] = [];
  if (base.kind === "image") kinds.push("image");
  if (names.includes("codeBlock") || base.kind === "code") kinds.push("code");
  if (linked && base.kind !== "image") kinds.push("link");
  if (names.includes("taskItem")) kinds.push("task");
  else if (names.includes("listItem")) kinds.push("list");
  if (base.tableCell) kinds.push("table");
  if (base.kind === "columns" || names.includes("column"))
    kinds.push("columns");
  return kinds;
}

function layerOf(base: EditorContext, kinds: EditorContextKind[]): DockLayer {
  if (base.selection && !(kinds.length === 1 && kinds[0] === "image")) {
    return "selection";
  }
  return kinds.length > 0 ? "context" : "rest";
}

function tableHeaderRow(editor: Editor): boolean {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    if ($from.node(depth).type.name !== "table") continue;
    return (
      $from.node(depth).firstChild?.firstChild?.type.name === "tableHeader"
    );
  }
  return false;
}

export function describeDock(editor: Editor): DockContext {
  const base = describeEditorContext(editor.state);
  const names = ancestorNames(editor);
  const linkHref = editor.isActive("link")
    ? stringAttr(editor.getAttributes("link").href)
    : null;
  const kinds = contextKinds(base, names, linkHref !== null);
  const columns = columnsContext(editor.state);
  const textStyle = editor.getAttributes("textStyle");
  const alignValue = base.lineAttrs.textAlign;
  const align = ALIGNMENTS.find(candidate => candidate === alignValue);
  const heading = base.lineAttrs.level;
  const selected = editor.state.selection;
  const codeAncestor = names.includes("codeBlock");

  return {
    layer: layerOf(base, kinds),
    kinds,
    marks: {
      bold: editor.isActive("bold"),
      italic: editor.isActive("italic"),
      underline: editor.isActive("underline"),
      strike: editor.isActive("strike"),
      code: editor.isActive("code"),
      link: linkHref !== null,
      veil: editor.isActive("veil"),
      subscript: editor.isActive("subscript"),
      superscript: editor.isActive("superscript"),
      highlight: editor.isActive("highlight"),
      color: stringAttr(textStyle.color),
      fontSize: stringAttr(textStyle.fontSize),
      highlightColor: stringAttr(editor.getAttributes("highlight").color),
    },
    align: align ?? "left",
    headingLevel: typeof heading === "number" ? heading : null,
    listKind: base.listDepth ? innermostList(names) : null,
    listActions: describeListActions(editor),
    table: base.tableCell ? { headerRow: tableHeaderRow(editor) } : null,
    columns: columns
      ? {
          count: columns.count,
          widths: columns.widths,
          index: Math.max(columns.index, 0),
        }
      : null,
    image:
      selected instanceof NodeSelection && selected.node.type.name === "image"
        ? { inColumns: names.includes("column") }
        : null,
    codeLanguage: codeAncestor
      ? stringAttr(editor.state.selection.$from.parent.attrs.language)
      : null,
    linkHref,
    canUndo: editor.can().undo(),
    canRedo: editor.can().redo(),
    empty: editor.isEmpty,
  };
}

export function sameDock(a: DockContext, b: DockContext): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
