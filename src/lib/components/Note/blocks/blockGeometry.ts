import type { EditorView } from "@tiptap/pm/view";
import type { Node as PMNode } from "@tiptap/pm/model";
import {
  canDrop,
  containers,
  isNoOp,
  slotsOf,
  type BlockUnit,
  type Slot,
} from "./moveBlock";

const CONTAINER_REACH_X = 6;
const CONTAINER_REACH_Y = 14;
const ATOM_LINE_HALF = 16;
const LAST_TEXT_SEARCH_STEPS = 24;

export interface Box {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export interface Landing {
  slot: Slot;
  left: number;
  right: number;
  y: number;
}

export function boxOf(view: EditorView, pos: number): Box | null {
  const dom = pos < 0 ? view.dom : view.nodeDOM(pos);
  if (!(dom instanceof HTMLElement)) return null;
  const rect = dom.getBoundingClientRect();
  if (pos >= 0) return rect;
  const style = getComputedStyle(dom);
  return {
    left: rect.left + parseFloat(style.paddingLeft),
    right: rect.right - parseFloat(style.paddingRight),
    top: rect.top,
    bottom: rect.bottom,
  };
}

function firstTextblockPos(unit: BlockUnit) {
  if (unit.node.isTextblock) return unit.pos + 1;
  let found: number | null = null;
  unit.node.descendants((node, offset) => {
    if (found !== null) return false;
    if (node.isTextblock) found = unit.pos + 1 + offset + 1;
    return found === null;
  });
  return found;
}

export function firstLineBounds(view: EditorView, unit: BlockUnit) {
  const box = boxOf(view, unit.pos);
  if (!box) return null;
  const textPos = firstTextblockPos(unit);
  if (textPos === null) {
    const half = Math.min((box.bottom - box.top) / 2, ATOM_LINE_HALF);
    return { top: box.top, bottom: box.top + half * 2 };
  }
  const coords = view.coordsAtPos(textPos);
  return { top: coords.top, bottom: coords.bottom };
}

export function firstLineCentre(view: EditorView, unit: BlockUnit) {
  const line = firstLineBounds(view, unit);
  if (!line) return null;
  const box = boxOf(view, unit.pos);
  if (firstTextblockPos(unit) === null && box) {
    return box.top + Math.min((box.bottom - box.top) / 2, ATOM_LINE_HALF);
  }
  return (line.top + line.bottom) / 2;
}

function lastTextRect(root: Element) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Node | null = root;
  while (node.lastChild) node = node.lastChild;
  walker.currentNode = node;
  for (let steps = 0; node && steps < LAST_TEXT_SEARCH_STEPS; steps += 1) {
    if (node.nodeType === Node.TEXT_NODE && node.textContent?.trim()) {
      const range = document.createRange();
      range.selectNodeContents(node);
      const rects = range.getClientRects();
      const last = rects[rects.length - 1];
      if (last) return last;
    }
    node = walker.previousNode();
  }
  return null;
}

export function lineAbove(view: EditorView, unit: BlockUnit) {
  let element = view.nodeDOM(unit.pos);
  while (element instanceof HTMLElement && element !== view.dom) {
    const previous = element.previousElementSibling;
    if (previous) {
      const text = lastTextRect(previous);
      if (text) return { bottom: text.bottom, right: text.right };
      return {
        bottom: previous.getBoundingClientRect().bottom,
        right: -Infinity,
      };
    }
    element = element.parentElement as HTMLElement;
  }
  return null;
}

function depthOf(doc: PMNode, container: BlockUnit) {
  return container.pos < 0 ? -1 : doc.resolve(container.pos).depth;
}

function reaches(box: Box, x: number, y: number) {
  return (
    x >= box.left - CONTAINER_REACH_X &&
    x <= box.right + CONTAINER_REACH_X &&
    y >= box.top - CONTAINER_REACH_Y &&
    y <= box.bottom + CONTAINER_REACH_Y
  );
}

function slotY(view: EditorView, container: BlockUnit, slot: Slot) {
  const childCount = container.node.childCount;
  const childBox = (index: number) => {
    let pos = container.pos + 1;
    for (let i = 0; i < index; i += 1) pos += container.node.child(i).nodeSize;
    return boxOf(view, pos);
  };
  const above = slot.index > 0 ? childBox(slot.index - 1) : null;
  const below = slot.index < childCount ? childBox(slot.index) : null;
  if (above && below) return (above.bottom + below.top) / 2;
  if (below) return below.top - 2;
  if (above) return above.bottom + 2;
  return null;
}

export function landingAt(
  view: EditorView,
  source: BlockUnit,
  x: number,
  y: number,
): Landing | null {
  const { doc } = view.state;
  const candidates = containers(doc)
    .map(container => ({ container, box: boxOf(view, container.pos) }))
    .filter(
      (entry): entry is { container: BlockUnit; box: Box } =>
        !!entry.box && (entry.container.pos < 0 || reaches(entry.box, x, y)),
    )
    .sort((a, b) => depthOf(doc, b.container) - depthOf(doc, a.container));

  for (const { container, box } of candidates) {
    let best: Landing | null = null;
    for (const slot of slotsOf(container)) {
      if (!canDrop(doc, source, slot)) continue;
      const lineY = slotY(view, container, slot);
      if (lineY === null) continue;
      if (!best || Math.abs(lineY - y) < Math.abs(best.y - y)) {
        best = { slot, left: box.left, right: box.right, y: lineY };
      }
    }
    if (best) return isNoOp(doc, source, best.slot) ? null : best;
  }
  return null;
}
