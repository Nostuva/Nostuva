import type { EditorContextKind } from "../editorContextState";
import type { DockLayer } from "./dockContext";

export interface DockMetrics {
  button: number;
  label: number;
}

export const MOUSE_METRICS: DockMetrics = { button: 36, label: 116 };

export const TOUCH_METRICS: DockMetrics = { button: 44, label: 84 };

export type DockGroupId =
  | "core"
  | "contextMain"
  | "contextExtra"
  | "move"
  | "marks"
  | "marksMore"
  | "text"
  | "line";

const CONTEXT_PARTS: Partial<Record<EditorContextKind, { extra: boolean }>> = {
  list: { extra: false },
  task: { extra: false },
  table: { extra: true },
  image: { extra: false },
  columns: { extra: true },
  code: { extra: false },
  link: { extra: false },
};

export function dockGroups(
  contextKind: EditorContextKind | null,
): DockGroupId[] {
  const parts = (contextKind && CONTEXT_PARTS[contextKind]) || null;
  const inList = contextKind === "list" || contextKind === "task";
  const groups: DockGroupId[] = ["core"];
  if (parts) groups.push("contextMain");
  if (parts?.extra) groups.push("contextExtra");
  if (inList) groups.push("move");
  groups.push("marks", "marksMore", "text", "line");
  if (!inList) groups.push("move");
  return groups;
}

export type ToolId =
  | "undo"
  | "redo"
  | "block"
  | "bold"
  | "italic"
  | "underline"
  | "strike"
  | "link"
  | "code"
  | "size"
  | "colour"
  | "highlight"
  | "spoiler"
  | "superscript"
  | "subscript"
  | "align"
  | "clear"
  | "moveUp"
  | "moveDown"
  | "outdent"
  | "indent"
  | "rowAbove"
  | "rowBelow"
  | "columnLeft"
  | "columnRight"
  | "deleteRow"
  | "deleteColumn"
  | "headerRow"
  | "deleteTable"
  | "addColumn"
  | "removeColumn"
  | "layout"
  | "unwrap"
  | "language"
  | "linkOpen"
  | "linkEdit"
  | "linkRemove"
  | "intoColumn"
  | "removeImage";

export interface DockRows {
  main: ToolId[];
  history: boolean;
  second: ToolId[];
  panel: boolean;
  selecting: boolean;
}

export interface DockRowsInput {
  kinds: readonly EditorContextKind[];
  layer: DockLayer;
}

const CARET_MAIN: ToolId[] = ["block", "bold", "italic"];

const SELECTION_MAIN: ToolId[] = [
  "bold",
  "italic",
  "underline",
  "link",
  "block",
];

const FORMAT_SELECTION: ToolId[] = [
  "size",
  "colour",
  "highlight",
  "spoiler",
  "superscript",
  "subscript",
  "strike",
  "align",
  "code",
  "clear",
];

const FORMAT_CARET: ToolId[] = [
  "underline",
  "size",
  "colour",
  "highlight",
  "spoiler",
  "strike",
  "align",
  "code",
  "superscript",
  "subscript",
  "clear",
];

const LIST_STRUCTURE: ToolId[] = ["outdent", "indent", "moveUp", "moveDown"];

const TABLE_STRUCTURE: ToolId[] = [
  "rowAbove",
  "rowBelow",
  "deleteRow",
  "columnLeft",
  "columnRight",
  "deleteColumn",
  "headerRow",
  "deleteTable",
];

export const TABLE_GROUP_STARTS: readonly ToolId[] = [
  "columnLeft",
  "headerRow",
  "deleteTable",
];

const COLUMNS_STRUCTURE: ToolId[] = [
  "addColumn",
  "removeColumn",
  "layout",
  "unwrap",
];

function structureOf(kinds: readonly EditorContextKind[]): ToolId[] {
  const tools: ToolId[] = [];
  if (kinds.includes("list") || kinds.includes("task")) {
    tools.push(...LIST_STRUCTURE);
  }
  if (kinds.includes("table")) tools.push(...TABLE_STRUCTURE);
  if (kinds.includes("columns")) tools.push(...COLUMNS_STRUCTURE);
  return tools;
}

function caretFormat(kinds: readonly EditorContextKind[]): ToolId[] {
  const blockMoves = !(
    kinds.includes("list") ||
    kinds.includes("task") ||
    kinds.includes("table")
  );
  return blockMoves
    ? [...FORMAT_CARET.slice(0, -1), "moveUp", "moveDown", "clear"]
    : FORMAT_CARET;
}

export function dockRows({ kinds, layer }: DockRowsInput): DockRows {
  if (kinds.includes("image")) {
    return {
      main: ["removeImage", "intoColumn"],
      history: true,
      second: [],
      panel: true,
      selecting: false,
    };
  }
  if (kinds.includes("code")) {
    return {
      main: ["language"],
      history: true,
      second: ["block"],
      panel: true,
      selecting: false,
    };
  }
  const structure = structureOf(kinds);
  if (layer === "selection") {
    return {
      main: SELECTION_MAIN,
      history: false,
      second: [...FORMAT_SELECTION, ...structure],
      panel: false,
      selecting: true,
    };
  }
  if (kinds.includes("link")) {
    return {
      main: ["linkOpen", "linkEdit", "linkRemove"],
      history: true,
      second: ["block", "bold", "italic", ...caretFormat(kinds)],
      panel: true,
      selecting: false,
    };
  }
  return {
    main: CARET_MAIN,
    history: true,
    second: [...structure, ...caretFormat(kinds)],
    panel: true,
    selecting: false,
  };
}

const DESKTOP_CONTEXT_MAIN: Partial<Record<EditorContextKind, ToolId[]>> = {
  list: ["outdent", "indent"],
  task: ["outdent", "indent"],
  table: ["rowAbove", "rowBelow", "deleteRow"],
  image: ["intoColumn", "removeImage"],
  columns: ["addColumn", "removeColumn"],
  code: ["language"],
  link: ["linkOpen", "linkEdit", "linkRemove"],
};

const DESKTOP_CONTEXT_EXTRA: Partial<Record<EditorContextKind, ToolId[]>> = {
  table: [
    "columnLeft",
    "columnRight",
    "deleteColumn",
    "headerRow",
    "deleteTable",
  ],
  columns: ["layout", "unwrap"],
};

export function desktopTools(
  group: DockGroupId,
  contextKind: EditorContextKind | null,
): ToolId[] {
  const kind = contextKind;
  switch (group) {
    case "core":
      return ["block", "undo", "redo"];
    case "contextMain":
      return (kind && DESKTOP_CONTEXT_MAIN[kind]) || [];
    case "contextExtra":
      return (kind && DESKTOP_CONTEXT_EXTRA[kind]) || [];
    case "move":
      return ["moveUp", "moveDown"];
    case "marks":
      return ["bold", "italic", "underline"];
    case "marksMore":
      return ["strike", "link"];
    case "text":
      return ["size", "colour", "highlight"];
    case "line":
      return ["align", "code", "spoiler", "superscript", "subscript", "clear"];
  }
}
