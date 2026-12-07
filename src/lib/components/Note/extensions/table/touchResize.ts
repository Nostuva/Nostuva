import { Extension } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { cellAround, TableMap } from "@tiptap/pm/tables";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

export const TABLE_COLUMN_FLOOR_PX = 150;
export const TABLE_PREVIEW_MIN_PX = 25;

const DRAG_THRESHOLD_PX = 4;

const gripsKey = new PluginKey<DecorationSet>("tableGrips");

const GRIP_CLASS = "table-col-grip";

export function flooredWidth(startWidth: number, dragged: number): number {
  return Math.max(TABLE_COLUMN_FLOOR_PX, Math.round(startWidth + dragged));
}

function createGrip(): HTMLElement {
  const grip = document.createElement("div");
  grip.className = GRIP_CLASS;
  grip.setAttribute("aria-hidden", "true");
  return grip;
}

function stopGripEvent() {
  return true;
}

function gripDecorations(doc: EditorView["state"]["doc"]): DecorationSet {
  const grips: Decoration[] = [];
  let tables = 0;
  doc.descendants((node, pos) => {
    if (node.type.spec.tableRole !== "table") return true;
    const table = tables++;
    let column = 0;
    node.firstChild?.forEach((cell, offset) => {
      const end = pos + 2 + offset + cell.nodeSize - 1;
      grips.push(
        Decoration.widget(end, createGrip, {
          side: 1,
          key: `table-grip-${table}-${column++}`,
          stopEvent: stopGripEvent,
        }),
      );
    });
    return false;
  });
  return DecorationSet.create(doc, grips);
}

function gripsFor(doc: EditorView["state"]["doc"]): DecorationSet {
  return typeof window !== "undefined" &&
    window.matchMedia("(pointer: coarse)").matches
    ? gripDecorations(doc)
    : DecorationSet.empty;
}

function columnOf(view: EditorView, cellDom: HTMLElement) {
  const $cell = cellAround(view.state.doc.resolve(view.posAtDOM(cellDom, 0)));
  if (!$cell) return null;
  const table = $cell.node(-1);
  const start = $cell.start(-1);
  const map = TableMap.get(table);
  const cell = $cell.nodeAfter!;
  return {
    table,
    start,
    map,
    column: map.colCount($cell.pos - start) + cell.attrs.colspan - 1,
  };
}

function writeColumnWidth(
  view: EditorView,
  cellDom: HTMLElement,
  width: number,
) {
  const found = columnOf(view, cellDom);
  if (!found) return;
  const { table, start, map, column } = found;
  const tr = view.state.tr;
  for (let row = 0; row < map.height; row++) {
    const index = column + row * map.width;
    if (row && map.map[index] === map.map[index - map.width]) continue;
    const pos = map.map[index];
    const attrs = table.nodeAt(pos)!.attrs;
    const part = attrs.colspan === 1 ? 0 : column - map.colCount(pos);
    if (attrs.colwidth?.[part] === width) continue;
    const colwidth: number[] = attrs.colwidth
      ? [...attrs.colwidth]
      : new Array(attrs.colspan).fill(0);
    colwidth[part] = width;
    tr.setNodeMarkup(start + pos, null, { ...attrs, colwidth });
  }
  if (tr.docChanged) view.dispatch(tr);
}

function previewColumn(table: HTMLTableElement, column: number, width: number) {
  const cols = [
    ...(table.querySelector("colgroup")?.children ?? []),
  ] as HTMLElement[];
  const col = cols[column];
  if (!col) return;
  col.style.width = `${width}px`;
  const total = cols.reduce(
    (sum, item) => sum + (parseFloat(item.style.width) || item.offsetWidth),
    0,
  );
  if (table.style.width) table.style.width = `${total}px`;
  else table.style.minWidth = `${total}px`;
}

function startDrag(view: EditorView, grip: HTMLElement, event: PointerEvent) {
  const cell = grip.closest("td, th") as HTMLElement | null;
  const table = grip.closest("table");
  const found = cell && columnOf(view, cell);
  if (!cell || !table || !found) return;
  const startX = event.clientX;
  const column = [...(table.querySelector("colgroup")?.children ?? [])][
    found.column
  ] as HTMLElement | undefined;
  const startWidth =
    column?.getBoundingClientRect().width || cell.getBoundingClientRect().width;
  let width = startWidth;
  let moved = false;
  grip.setPointerCapture(event.pointerId);
  grip.classList.add("is-dragging");
  const move = (next: PointerEvent) => {
    if (Math.abs(next.clientX - startX) < DRAG_THRESHOLD_PX && !moved) return;
    moved = true;
    width = flooredWidth(startWidth, next.clientX - startX);
    previewColumn(table, found.column, width);
  };
  const finish = () => {
    grip.removeEventListener("pointermove", move);
    grip.removeEventListener("pointerup", finish);
    grip.removeEventListener("pointercancel", finish);
    grip.classList.remove("is-dragging");
    if (moved) writeColumnWidth(view, cell, width);
  };
  grip.addEventListener("pointermove", move);
  grip.addEventListener("pointerup", finish);
  grip.addEventListener("pointercancel", finish);
}

export const TableTouchResize = Extension.create({
  name: "tableTouchResize",

  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: gripsKey,
        state: {
          init: (_, state) => gripsFor(state.doc),
          apply: (tr, grips) =>
            tr.docChanged ? gripsFor(tr.doc) : grips.map(tr.mapping, tr.doc),
        },
        props: {
          decorations: state =>
            editor.isEditable ? gripsKey.getState(state) : DecorationSet.empty,
          handleDOMEvents: {
            pointerdown(view, event) {
              const grip = (event.target as HTMLElement).closest?.(
                `.${GRIP_CLASS}`,
              );
              if (!grip || !view.editable) return false;
              startDrag(view, grip as HTMLElement, event);
              event.preventDefault();
              return true;
            },
          },
        },
      }),
    ];
  },
});
