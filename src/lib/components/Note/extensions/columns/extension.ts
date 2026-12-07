import { Node, mergeAttributes } from "@tiptap/core";
import {
  addColumn,
  goToColumn,
  insertColumns,
  moveToNextColumn,
  moveToPreviousColumn,
  removeColumn,
  setColumnWidth,
  setColumnWidths,
  unwrapColumns,
} from "./commands";
import { COLUMN_NODE, COLUMNS_NODE } from "./context";
import { columnsNodeView } from "./nodeView";
import {
  createColumnsActivePlugin,
  createColumnsNormalizer,
} from "./normalize";
import { createColumnsRevealPlugin } from "./reveal";
import { equalWidths, parseWidthsAttribute, widthsTemplate } from "./widths";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    columns: {
      insertColumns: (count: number) => ReturnType;
      addColumn: (side: "before" | "after") => ReturnType;
      removeColumn: () => ReturnType;
      setColumnWidth: (index: number, percent: number) => ReturnType;
      setColumnWidths: (widths: number[]) => ReturnType;
      unwrapColumns: () => ReturnType;
      focusNextColumn: () => ReturnType;
      focusPreviousColumn: () => ReturnType;
      stepToColumn: (direction: 1 | -1) => ReturnType;
    };
  }
}

export const Column = Node.create({
  name: COLUMN_NODE,
  content: "block+",
  isolating: true,

  parseHTML() {
    return [{ tag: 'div[data-type="column"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "div",
      mergeAttributes(HTMLAttributes, {
        "data-type": "column",
        class: "columns-column",
      }),
      0,
    ];
  },
});

export const Columns = Node.create({
  name: COLUMNS_NODE,
  group: "block",
  content: "column{2,10}",
  isolating: true,

  addAttributes() {
    return {
      widths: {
        default: equalWidths(2),
        parseHTML: element =>
          parseWidthsAttribute(element.getAttribute("data-widths")),
        renderHTML: attributes => ({
          "data-widths": (attributes.widths as number[]).join(","),
          style: `--columns-template: ${widthsTemplate(attributes.widths)}`,
        }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'div[data-type="columns"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "div",
      mergeAttributes(HTMLAttributes, {
        "data-type": "columns",
        class: "columns-block",
      }),
      0,
    ];
  },

  addNodeView() {
    return columnsNodeView;
  },

  addCommands() {
    return {
      insertColumns:
        count =>
        ({ state, dispatch }) =>
          insertColumns(count)(state, dispatch),
      addColumn:
        side =>
        ({ state, dispatch }) =>
          addColumn(side)(state, dispatch),
      removeColumn:
        () =>
        ({ state, dispatch }) =>
          removeColumn()(state, dispatch),
      setColumnWidth:
        (index, percent) =>
        ({ state, dispatch }) =>
          setColumnWidth(index, percent)(state, dispatch),
      setColumnWidths:
        widths =>
        ({ state, dispatch }) =>
          setColumnWidths(widths)(state, dispatch),
      unwrapColumns:
        () =>
        ({ state, dispatch }) =>
          unwrapColumns()(state, dispatch),
      focusNextColumn:
        () =>
        ({ state, dispatch }) =>
          moveToNextColumn(state, dispatch),
      focusPreviousColumn:
        () =>
        ({ state, dispatch }) =>
          moveToPreviousColumn(state, dispatch),
      stepToColumn:
        direction =>
        ({ state, dispatch }) =>
          goToColumn(direction)(state, dispatch),
    };
  },

  addKeyboardShortcuts() {
    return {
      Tab: ({ editor }) => editor.commands.focusNextColumn(),
      "Shift-Tab": ({ editor }) => editor.commands.focusPreviousColumn(),
    };
  },

  addProseMirrorPlugins() {
    return [
      createColumnsNormalizer(),
      createColumnsActivePlugin(),
      createColumnsRevealPlugin(),
    ];
  },
});
