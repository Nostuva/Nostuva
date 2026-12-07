import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { EditorView } from "@tiptap/pm/view";
import { locateColumns } from "./context";

const revealKey = new PluginKey("columnsReveal");
const EDGE_PX = 12;

export function reducedMotion(): boolean {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

export function revealCaretColumn(view: EditorView): void {
  const location = locateColumns(view.state);
  if (!location || location.columnIndex < 0) return;
  const block = view.nodeDOM(location.pos);
  if (!(block instanceof HTMLElement)) return;
  const scroller = block.querySelector<HTMLElement>(".columns-scroll");
  const grid = block.querySelector<HTMLElement>(".columns-grid");
  const column = grid?.children[location.columnIndex];
  if (!scroller || !column) return;
  if (scroller.scrollWidth <= scroller.clientWidth + 1) return;

  const view_ = scroller.getBoundingClientRect();
  const box = column.getBoundingClientRect();
  const hiddenLeft = view_.left + EDGE_PX - box.left;
  const hiddenRight = box.right - (view_.right - EDGE_PX);
  const delta =
    hiddenLeft > 0 ? -hiddenLeft : hiddenRight > 0 ? hiddenRight : 0;
  if (delta === 0) return;
  scroller.scrollTo({
    left: scroller.scrollLeft + delta,
    behavior: reducedMotion() ? "auto" : "smooth",
  });
}

export function createColumnsRevealPlugin(): Plugin {
  return new Plugin({
    key: revealKey,
    view() {
      return {
        update(view, previous) {
          const moved = !view.state.selection.eq(previous.selection);
          const reshaped = !view.state.doc.eq(previous.doc);
          if (moved || reshaped) revealCaretColumn(view);
        },
      };
    },
  });
}
