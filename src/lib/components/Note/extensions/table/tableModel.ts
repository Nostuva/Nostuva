import { TextSelection } from "@tiptap/pm/state";
import type { Node as PMNode } from "@tiptap/pm/model";
import { CellSelection, cellAround } from "@tiptap/pm/tables";
import type { EditorView } from "@tiptap/pm/view";

export interface TableAt {
  pos: number;
  node: PMNode;
}

export function tableAt(
  view: EditorView,
  wrapper: HTMLElement,
): TableAt | null {
  let found: TableAt | null = null;
  view.state.doc.descendants((node, pos) => {
    if (found) return false;
    if (node.type.spec.tableRole !== "table") return true;
    if (view.nodeDOM(pos) === wrapper) found = { pos, node };
    return false;
  });
  return found;
}

function cellPosition(view: EditorView, cell: HTMLElement) {
  const $cell = cellAround(view.state.doc.resolve(view.posAtDOM(cell, 0)));
  return $cell ?? null;
}

export function selectRowOf(view: EditorView, cell: HTMLElement) {
  const $cell = cellPosition(view, cell);
  if (!$cell) return;
  view.dispatch(view.state.tr.setSelection(CellSelection.rowSelection($cell)));
}

export function selectColumnOf(view: EditorView, cell: HTMLElement) {
  const $cell = cellPosition(view, cell);
  if (!$cell) return;
  view.dispatch(view.state.tr.setSelection(CellSelection.colSelection($cell)));
}

export function selectFirstCell(view: EditorView, wrapper: HTMLElement) {
  const first = wrapper.querySelector<HTMLElement>("td, th");
  if (!first) return;
  const pos = view.posAtDOM(first, 0);
  view.dispatch(
    view.state.tr.setSelection(TextSelection.near(view.state.doc.resolve(pos))),
  );
}

export function setPinFirstColumn(
  view: EditorView,
  wrapper: HTMLElement,
  pinned: boolean,
) {
  const table = tableAt(view, wrapper);
  if (!table) return;
  view.dispatch(
    view.state.tr.setNodeMarkup(table.pos, undefined, {
      ...table.node.attrs,
      pinFirstColumn: pinned,
    }),
  );
}

export function caretTableWrapper(view: EditorView): HTMLElement | null {
  const { $from } = view.state.selection;
  for (let depth = $from.depth; depth > 0; depth -= 1) {
    if ($from.node(depth).type.spec.tableRole !== "table") continue;
    const dom = view.nodeDOM($from.before(depth));
    if (!(dom instanceof HTMLElement)) return null;
    return dom.classList.contains("tableWrapper")
      ? dom
      : dom.closest<HTMLElement>(".tableWrapper");
  }
  return null;
}
