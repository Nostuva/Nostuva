export const DOCK_SELECTOR = '[role="toolbar"][aria-label="Editor toolbar"]';
export const CARET_DOCK_GAP = 10;

export function dockTopEdge(): number | null {
  const dock = document.querySelector<HTMLElement>(DOCK_SELECTOR);
  if (!dock || dock.getClientRects().length === 0) return null;
  const box = dock.getBoundingClientRect();
  return box.bottom > window.innerHeight / 2 ? box.top : null;
}

export interface CaretScrollInput {
  caretTop: number;
  caretBottom: number;
  boxTop: number;
  boxBottom: number;
  dockTop: number;
}

export function caretScrollDelta(input: CaretScrollInput): number {
  const { caretTop, caretBottom, boxTop, boxBottom, dockTop } = input;
  const limit = Math.min(boxBottom, dockTop) - CARET_DOCK_GAP;
  if (caretBottom > limit) return caretBottom - limit;
  if (caretTop < boxTop) return caretTop - boxTop;
  return 0;
}

export function overlapUnderDock(boxBottom: number, dockTop: number): number {
  return Math.max(0, boxBottom - (dockTop - CARET_DOCK_GAP));
}

export function scrollParentOf(element: HTMLElement): HTMLElement | null {
  for (let node = element.parentElement; node; node = node.parentElement) {
    const { overflowY } = getComputedStyle(node);
    const scrolls = overflowY !== "visible" && overflowY !== "clip";
    if (scrolls && node.scrollHeight > node.clientHeight) return node;
  }
  return null;
}
