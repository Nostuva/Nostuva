import { Fragment, type Node as PMNode } from "@tiptap/pm/model";
import { closeHistory } from "@tiptap/pm/history";
import {
  NodeSelection,
  Selection,
  type EditorState,
  type Transaction,
} from "@tiptap/pm/state";

const LIST_TYPES = new Set(["bulletList", "orderedList", "taskList"]);
const CONTAINER_TYPES = new Set(["doc", "column", ...LIST_TYPES]);
const TOP_LEVEL_ONLY = new Set(["columns"]);

export interface BlockUnit {
  pos: number;
  node: PMNode;
}

export interface Slot {
  containerPos: number;
  index: number;
  pos: number;
}

export function isContainer(node: PMNode) {
  return CONTAINER_TYPES.has(node.type.name);
}

export function isList(node: PMNode) {
  return LIST_TYPES.has(node.type.name);
}

export function unitChain(doc: PMNode, pos: number): BlockUnit[] {
  const units: BlockUnit[] = [];
  const $pos = doc.resolve(pos);
  for (let depth = 1; depth <= $pos.depth; depth += 1) {
    if (isContainer($pos.node(depth - 1))) {
      units.push({ pos: $pos.before(depth), node: $pos.node(depth) });
    }
  }
  const after = $pos.nodeAfter;
  if (after && after.isAtom && !after.isInline && isContainer($pos.parent)) {
    units.push({ pos, node: after });
  }
  return units;
}

function insideColumn(doc: PMNode, unit: BlockUnit) {
  const $pos = doc.resolve(unit.pos);
  for (let depth = $pos.depth; depth >= 0; depth -= 1) {
    if ($pos.node(depth).type.name === "column") return true;
  }
  return false;
}

export function outerAndInner(doc: PMNode, chain: BlockUnit[]) {
  const nested = chain.filter(unit => insideColumn(doc, unit));
  const outer = chain.filter(unit => !insideColumn(doc, unit)).at(-1) ?? null;
  return { outer, inner: nested.at(-1) ?? null };
}

export function unitsAtSelection(state: EditorState) {
  const { selection, doc } = state;
  const chain =
    selection instanceof NodeSelection
      ? unitChain(doc, selection.from)
      : unitChain(doc, selection.$from.pos);
  return outerAndInner(doc, chain);
}

export function containers(doc: PMNode): BlockUnit[] {
  const found: BlockUnit[] = [{ pos: -1, node: doc }];
  doc.descendants((node, pos) => {
    if (isContainer(node)) found.push({ pos, node });
    return !node.isTextblock;
  });
  return found;
}

export function slotsOf(container: BlockUnit): Slot[] {
  const start = container.pos + 1;
  const slots: Slot[] = [];
  let offset = 0;
  for (let index = 0; index <= container.node.childCount; index += 1) {
    slots.push({ containerPos: container.pos, index, pos: start + offset });
    if (index < container.node.childCount) {
      offset += container.node.child(index).nodeSize;
    }
  }
  return slots;
}

function containerAt(doc: PMNode, containerPos: number) {
  return containerPos < 0 ? doc : doc.nodeAt(containerPos);
}

function sourceListType(doc: PMNode, source: BlockUnit) {
  const parent = doc.resolve(source.pos).parent;
  return isList(parent) ? parent.type : null;
}

function nodeForContainer(
  doc: PMNode,
  source: BlockUnit,
  container: PMNode,
): PMNode {
  const listType = sourceListType(doc, source);
  if (!listType || isList(container)) return source.node;
  return listType.create(null, source.node);
}

export function canDrop(doc: PMNode, source: BlockUnit, slot: Slot) {
  const end = source.pos + source.node.nodeSize;
  if (slot.pos > source.pos && slot.pos < end) return false;
  const container = containerAt(doc, slot.containerPos);
  if (!container) return false;
  if (TOP_LEVEL_ONLY.has(source.node.type.name) && container !== doc) {
    return false;
  }
  const node = nodeForContainer(doc, source, container);
  return container.canReplace(slot.index, slot.index, Fragment.from(node));
}

export function isNoOp(doc: PMNode, source: BlockUnit, slot: Slot) {
  const $source = doc.resolve(source.pos);
  const parentPos = $source.depth === 0 ? -1 : $source.before();
  if (parentPos !== slot.containerPos) return false;
  const index = $source.index();
  return slot.index === index || slot.index === index + 1;
}

function removalRange(doc: PMNode, source: BlockUnit) {
  let from = source.pos;
  let to = source.pos + source.node.nodeSize;
  let $from = doc.resolve(from);
  while (isList($from.parent) && $from.parent.childCount === 1) {
    from = $from.before();
    to = $from.after();
    $from = doc.resolve(from);
  }
  const parent = $from.parent;
  const leavesEmpty =
    parent.childCount === 1 &&
    (parent.type.name === "column" || parent.type.name === "doc");
  return { from, to, leavesEmpty };
}

function adjacentListSlot(
  doc: PMNode,
  insertPos: number,
  listType: PMNode["type"],
) {
  const $insert = doc.resolve(insertPos);
  const before = $insert.nodeBefore;
  if (before?.type === listType) return insertPos - 1;
  const after = $insert.nodeAfter;
  if (after?.type === listType) return insertPos + 1;
  return null;
}

function placeNode(
  tr: Transaction,
  insertPos: number,
  source: BlockUnit,
  listType: PMNode["type"] | null,
) {
  const container = tr.doc.resolve(insertPos).parent;
  if (listType && !isList(container)) {
    const intoList = adjacentListSlot(tr.doc, insertPos, listType);
    if (intoList !== null) {
      tr.insert(intoList, source.node);
      return intoList;
    }
    tr.insert(insertPos, listType.create(null, source.node));
    return insertPos + 1;
  }
  tr.insert(insertPos, source.node);
  return insertPos;
}

function selectMoved(tr: Transaction, nodePos: number) {
  const node = tr.doc.nodeAt(nodePos);
  if (!node) return;
  if (NodeSelection.isSelectable(node) && !node.isTextblock && node.isAtom) {
    tr.setSelection(NodeSelection.create(tr.doc, nodePos));
    return;
  }
  tr.setSelection(Selection.near(tr.doc.resolve(nodePos + 1)));
}

export function moveBlock(
  state: EditorState,
  source: BlockUnit,
  slot: Slot,
): Transaction | null {
  const { doc } = state;
  if (!canDrop(doc, source, slot) || isNoOp(doc, source, slot)) return null;
  const listType = sourceListType(doc, source);
  const { from, to, leavesEmpty } = removalRange(doc, source);
  const tr = state.tr;
  if (leavesEmpty) {
    tr.replaceWith(from, to, state.schema.nodes.paragraph.create());
  } else {
    tr.delete(from, to);
  }
  const insertPos = tr.mapping.map(slot.pos, slot.pos <= from ? -1 : 1);
  const nodePos = placeNode(tr, insertPos, source, listType);
  selectMoved(tr, nodePos);
  return closeHistory(tr);
}

export function historyBoundary(state: EditorState) {
  return closeHistory(state.tr.setMeta("addToHistory", false));
}
