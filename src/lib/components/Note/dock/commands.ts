import type { ChainedCommands, Editor } from "@tiptap/core";
import type { Node as ProseNode } from "@tiptap/pm/model";
import { NodeSelection, TextSelection, type Selection } from "@tiptap/pm/state";
import { equalWidths, TWO_COLUMN_PRESETS } from "../extensions/columns/widths";
import type { TextAlignment } from "../extensions/textStyle";
import type { ListKind } from "./dockContext";

export type BlockKind =
  | "text"
  | "h1"
  | "h2"
  | "h3"
  | "bullet"
  | "ordered"
  | "task"
  | "quote"
  | "code";

export const BLOCK_LABELS: Record<BlockKind, string> = {
  text: "Text",
  h1: "Heading 1",
  h2: "Heading 2",
  h3: "Heading 3",
  bullet: "Bullets",
  ordered: "Numbers",
  task: "Tasks",
  quote: "Quote",
  code: "Code",
};

export const BLOCK_KINDS = Object.keys(BLOCK_LABELS) as BlockKind[];

export type UploadSource = "image" | "file";

export type BlockHow =
  | { kind: "turn"; apply: (chain: ChainedCommands) => ChainedCommands }
  | { kind: "insert"; apply: (chain: ChainedCommands) => ChainedCommands }
  | { kind: "upload"; source: UploadSource };

export interface BlockChoice {
  id: string;
  title: string;
  icon: string;
  columns?: number;
  how: BlockHow;
}

export interface BlockAvailability {
  image: boolean;
  file: boolean;
}

const BLOCK_ICON_NAMES: Record<BlockKind, string> = {
  text: "T",
  h1: "H1",
  h2: "H2",
  h3: "H3",
  bullet: "listBullet",
  ordered: "listOrdered",
  task: "listTask",
  quote: "quote",
  code: "code",
};

const COLUMN_COUNTS = [2, 3, 4] as const;

export function blockChoices(available: BlockAvailability): BlockChoice[] {
  const turned: BlockChoice[] = BLOCK_KINDS.map(kind => ({
    id: kind,
    title: BLOCK_LABELS[kind],
    icon: BLOCK_ICON_NAMES[kind],
    how: { kind: "turn", apply: chain => setBlock(chain, kind) },
  }));
  const columns: BlockChoice[] = COLUMN_COUNTS.map(count => ({
    id: `columns-${count}`,
    title: `${count} columns`,
    icon: `columns${count}`,
    columns: count,
    how: { kind: "turn", apply: chain => chain.insertColumns(count) },
  }));
  const inserted: BlockChoice[] = [
    {
      id: "divider",
      title: "Divider",
      icon: "divider",
      how: { kind: "insert", apply: chain => chain.setHorizontalRule() },
    },
    {
      id: "table",
      title: "Table",
      icon: "table",
      how: {
        kind: "insert",
        apply: chain => chain.insertTable({ rows: 3, cols: 3 }),
      },
    },
  ];
  const uploads: BlockChoice[] = [];
  if (available.image) {
    uploads.push({
      id: "image",
      title: "Image",
      icon: "image",
      how: { kind: "upload", source: "image" },
    });
  }
  if (available.file) {
    uploads.push({
      id: "file",
      title: "File",
      icon: "file",
      how: { kind: "upload", source: "file" },
    });
  }
  return [...turned, ...inserted, ...columns, ...uploads];
}

export const ALIGNMENT_LABELS: Record<TextAlignment, string> = {
  left: "Left",
  center: "Centre",
  right: "Right",
  justify: "Justify",
};

export const CODE_LANGUAGES = [
  { label: "Plain text", value: "plaintext" },
  { label: "TypeScript", value: "typescript" },
  { label: "JavaScript", value: "javascript" },
  { label: "Python", value: "python" },
  { label: "Rust", value: "rust" },
  { label: "Go", value: "go" },
  { label: "JSON", value: "json" },
  { label: "Bash", value: "bash" },
  { label: "CSS", value: "css" },
  { label: "HTML", value: "xml" },
  { label: "SQL", value: "sql" },
  { label: "Markdown", value: "markdown" },
] as const;

export interface ColumnLayout {
  id: string;
  label: string;
  widths: readonly number[];
}

export function columnLayouts(count: number): ColumnLayout[] {
  if (count !== 2) {
    return [{ id: "equal", label: "Equal", widths: equalWidths(count) }];
  }
  const labels = ["Equal", "Wide left", "Wide right"];
  return TWO_COLUMN_PRESETS.map((widths, index) => ({
    id: `preset-${index}`,
    label: labels[index] ?? "Preset",
    widths,
  }));
}

export function sameLayout(
  a: readonly number[],
  b: readonly number[],
): boolean {
  return a.length === b.length && a.every((value, i) => value === b[i]);
}

export function currentBlock(editor: Editor): BlockKind {
  if (editor.isActive("codeBlock")) return "code";
  if (editor.isActive("blockquote")) return "quote";
  if (editor.isActive("taskItem")) return "task";
  if (editor.isActive("orderedList")) return "ordered";
  if (editor.isActive("bulletList")) return "bullet";
  for (const level of [1, 2, 3] as const) {
    if (editor.isActive("heading", { level })) return `h${level}`;
  }
  return "text";
}

export function setBlock(chain: ChainedCommands, kind: BlockKind) {
  switch (kind) {
    case "text":
      return chain.clearNodes().setParagraph();
    case "h1":
      return chain.setHeading({ level: 1 });
    case "h2":
      return chain.setHeading({ level: 2 });
    case "h3":
      return chain.setHeading({ level: 3 });
    case "bullet":
      return chain.toggleBulletList();
    case "ordered":
      return chain.toggleOrderedList();
    case "task":
      return chain.toggleTaskList();
    case "quote":
      return chain.setBlockquote();
    case "code":
      return chain.toggleCodeBlock();
  }
}

export function inBlankBlock(chain: ChainedCommands, editor: Editor) {
  const { selection } = editor.state;
  const { $to } = selection;
  const blank =
    selection.empty && $to.parent.isTextblock && $to.parent.content.size === 0;
  if (blank) return chain;
  const after = $to.depth === 0 ? $to.pos : $to.after();
  return chain.insertContentAt(after, { type: "paragraph" });
}

export function openSlashMenu(editor: Editor) {
  inBlankBlock(editor.chain().focus(), editor).insertContent("/").run();
}

const LIST_ITEMS = new Set(["listItem", "taskItem"]);

function listItemDepth(editor: Editor): number | null {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    if (LIST_ITEMS.has($from.node(depth).type.name)) return depth;
  }
  return null;
}

export function canMoveListItem(editor: Editor, direction: -1 | 1): boolean {
  const depth = listItemDepth(editor);
  if (depth === null) return false;
  const { $from } = editor.state.selection;
  const target = $from.index(depth - 1) + direction;
  return target >= 0 && target < $from.node(depth - 1).childCount;
}

export interface ListActions {
  itemType: "listItem" | "taskItem" | null;
  up: boolean;
  down: boolean;
  outdent: boolean;
  indent: boolean;
}

export function describeListActions(editor: Editor): ListActions {
  const depth = listItemDepth(editor);
  const itemType =
    depth === null
      ? null
      : (editor.state.selection.$from.node(depth).type.name as
          "listItem" | "taskItem");
  return {
    itemType,
    up: canMoveListItem(editor, -1),
    down: canMoveListItem(editor, 1),
    outdent: itemType !== null && editor.can().liftListItem(itemType),
    indent: itemType !== null && editor.can().sinkListItem(itemType),
  };
}

export function moveListItem(editor: Editor, direction: -1 | 1): boolean {
  if (!canMoveListItem(editor, direction)) return false;
  const depth = listItemDepth(editor)!;
  const { state } = editor;
  const { $from } = state.selection;
  const list = $from.node(depth - 1);
  const target = $from.index(depth - 1) + direction;
  const item = $from.node(depth);
  const start = $from.before(depth);
  const neighbour = list.child(target);
  const tr = state.tr;
  if (direction < 0) {
    tr.delete(start, start + item.nodeSize);
    tr.insert(start - neighbour.nodeSize, item);
    tr.setSelection(
      TextSelection.create(tr.doc, $from.pos - neighbour.nodeSize),
    );
  } else {
    tr.insert(start + item.nodeSize + neighbour.nodeSize, item);
    tr.delete(start, start + item.nodeSize);
    tr.setSelection(
      TextSelection.create(tr.doc, $from.pos + neighbour.nodeSize),
    );
  }
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

const LIST_FOR = {
  bullet: { list: "bulletList", item: "listItem" },
  ordered: { list: "orderedList", item: "listItem" },
  task: { list: "taskList", item: "taskItem" },
} as const satisfies Record<ListKind, { list: string; item: string }>;

const LIST_CONTAINER_NAMES = new Set<string>(
  Object.values(LIST_FOR).map(entry => entry.list),
);

export function convertList(editor: Editor, kind: ListKind): boolean {
  const { state } = editor;
  const { $from, from, to } = state.selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    const node = $from.node(depth);
    if (!LIST_CONTAINER_NAMES.has(node.type.name)) continue;
    const { schema } = state;
    const target = LIST_FOR[kind];
    const itemType = schema.nodes[target.item];
    const children: ProseNode[] = [];
    node.forEach(child =>
      children.push(
        child.type === itemType
          ? child
          : itemType.create(
              kind === "task" ? { checked: false, state: "pending" } : null,
              child.content,
            ),
      ),
    );
    const replacement = schema.nodes[target.list].create(null, children);
    const start = $from.before(depth);
    const tr = state.tr.replaceWith(start, start + node.nodeSize, replacement);
    tr.setSelection(TextSelection.create(tr.doc, from, to));
    editor.view.dispatch(tr);
    return true;
  }
  return false;
}

export function moveImageIntoColumns(editor: Editor): boolean {
  const { state } = editor;
  const { selection } = state;
  if (!(selection instanceof NodeSelection)) return false;
  if (selection.node.type.name !== "image") return false;
  const { columns, column, paragraph } = state.schema.nodes;
  if (!columns || !column) return false;
  const image = selection.node;
  const first = image.type.isInline ? paragraph.create(null, image) : image;
  const wrapped = columns.create({ widths: equalWidths(2) }, [
    column.create(null, first),
    column.create(null, paragraph.create()),
  ]);
  const tr = state.tr.replaceSelectionWith(wrapped);
  const imagePosition = selection.from + 2 + (image.type.isInline ? 1 : 0);
  tr.setSelection(NodeSelection.create(tr.doc, imagePosition));
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

export function normalizeUrl(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const withProtocol = /^[a-zA-Z][a-zA-Z\d+\-.]*:/.test(trimmed)
    ? trimmed
    : `https://${trimmed}`;
  try {
    return new URL(withProtocol).toString();
  } catch {
    return null;
  }
}

export function pastedLinkTarget(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed || /\s/.test(trimmed)) return null;
  if (!/^https?:\/\//i.test(trimmed) && !/^www\.[^.]+\./i.test(trimmed)) {
    return null;
  }
  return normalizeUrl(trimmed);
}

export function linkForSelection(
  selection: Selection,
  pastedText: string,
): string | null {
  if (!(selection instanceof TextSelection) || selection.empty) return null;
  return pastedLinkTarget(pastedText);
}

export function normalizeColour(value: string): string | null {
  const hex = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value.trim());
  if (!hex) return null;
  const digits =
    hex[1].length === 3
      ? [...hex[1]].map(digit => digit + digit).join("")
      : hex[1];
  return `#${digits.toLowerCase()}`;
}

function movableBlockDepth(editor: Editor): number | null {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth >= 1; depth -= 1) {
    const parent = $from.node(depth - 1).type.name;
    if (parent === "doc" || parent === "column") return depth;
  }
  return null;
}

export function canMoveBlock(editor: Editor, direction: -1 | 1): boolean {
  const depth = movableBlockDepth(editor);
  if (depth === null) return false;
  const { $from } = editor.state.selection;
  const target = $from.index(depth - 1) + direction;
  return target >= 0 && target < $from.node(depth - 1).childCount;
}

export function moveBlock(editor: Editor, direction: -1 | 1): boolean {
  if (!canMoveBlock(editor, direction)) return false;
  const depth = movableBlockDepth(editor)!;
  const { state } = editor;
  const { $from } = state.selection;
  const siblings = $from.node(depth - 1);
  const block = $from.node(depth);
  const neighbour = siblings.child($from.index(depth - 1) + direction);
  const start = $from.before(depth);
  const offset = $from.pos - start;
  const tr = state.tr;
  if (direction < 0) {
    const insertAt = start - neighbour.nodeSize;
    tr.delete(start, start + block.nodeSize).insert(insertAt, block);
    tr.setSelection(TextSelection.near(tr.doc.resolve(insertAt + offset)));
  } else {
    const insertAt = start + block.nodeSize + neighbour.nodeSize;
    tr.insert(insertAt, block).delete(start, start + block.nodeSize);
    tr.setSelection(
      TextSelection.near(tr.doc.resolve(insertAt - block.nodeSize + offset)),
    );
  }
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

export function canMoveUnit(editor: Editor, direction: -1 | 1): boolean {
  return listItemDepth(editor) !== null
    ? canMoveListItem(editor, direction)
    : canMoveBlock(editor, direction);
}

export function moveUnit(editor: Editor, direction: -1 | 1): boolean {
  return listItemDepth(editor) !== null
    ? moveListItem(editor, direction)
    : moveBlock(editor, direction);
}
