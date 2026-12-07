import type { MarkType, Node as ProseMirrorNode } from "@tiptap/pm/model";
import type { EditorState, Transaction } from "@tiptap/pm/state";
import { VEIL_MARK } from "./constants";
import { createVeilId, revealMeta, veilKey, veilStateOf } from "./plugin";
import { collectSegments, veilIdOf } from "./segments";

function isFullyVeiled(
  doc: ProseMirrorNode,
  from: number,
  to: number,
  type: MarkType,
): boolean {
  let covered = true;
  let seen = false;
  doc.nodesBetween(from, to, node => {
    if (!node.isText) return true;
    seen = true;
    if (!type.isInSet(node.marks)) covered = false;
    return false;
  });
  return seen && covered;
}

function veilUnveiledRuns(
  tr: Transaction,
  from: number,
  to: number,
  type: MarkType,
  id: string,
) {
  const mark = type.create({ id });
  tr.doc.nodesBetween(from, to, (node, position) => {
    if (!node.isText || type.isInSet(node.marks)) return true;
    tr.addMark(
      Math.max(from, position),
      Math.min(to, position + node.nodeSize),
      mark,
    );
    return false;
  });
}

function adjacentTextblock(
  doc: ProseMirrorNode,
  position: number,
  direction: 1 | -1,
): ProseMirrorNode | null {
  const $position = doc.resolve(position);
  const edge = direction < 0 ? 0 : $position.parent.content.size;
  if (!$position.parent.isTextblock || $position.parentOffset !== edge) {
    return null;
  }
  for (let depth = $position.depth; depth > 0; depth -= 1) {
    const holder = $position.node(depth - 1);
    const next = $position.index(depth - 1) + direction;
    if (next < 0 || next >= holder.childCount) continue;
    let node: ProseMirrorNode | null = holder.child(next);
    while (node && !node.isTextblock) {
      node = direction < 0 ? node.lastChild : node.firstChild;
    }
    return node;
  }
  return null;
}

function neighbour(
  doc: ProseMirrorNode,
  position: number,
  direction: 1 | -1,
): ProseMirrorNode | null {
  const $position = doc.resolve(position);
  const near = direction < 0 ? $position.nodeBefore : $position.nodeAfter;
  if (near) return near;
  const block = adjacentTextblock(doc, position, direction);
  if (!block) return null;
  return direction < 0 ? block.lastChild : block.firstChild;
}

function growingIds(
  doc: ProseMirrorNode,
  ranges: { from: number; to: number }[],
): string[] {
  const ids: string[] = [];
  const note = (node: ProseMirrorNode | null) => {
    const id = node ? veilIdOf(node) : null;
    if (id !== null && !ids.includes(id)) ids.push(id);
  };
  for (const { from, to } of ranges) {
    note(neighbour(doc, from, -1));
    doc.nodesBetween(from, to, node => {
      if (node.isText) note(node);
      return !node.isText;
    });
    note(neighbour(doc, to, 1));
  }
  return ids;
}

function firstInDocument(doc: ProseMirrorNode, ids: string[]): string | null {
  const order = collectSegments(doc);
  return order.find(segment => ids.includes(segment.id))?.id ?? null;
}

export function applyVeilToggle(state: EditorState, tr: Transaction) {
  const type = state.schema.marks[VEIL_MARK];
  const { selection } = state;

  if (selection.empty) {
    const active = type.isInSet(state.storedMarks ?? selection.$from.marks());
    if (active) {
      tr.removeStoredMark(type);
      return;
    }
    const id = createVeilId();
    tr.addStoredMark(type.create({ id }));
    tr.setMeta(veilKey, revealMeta([id]));
    return;
  }

  const fully = selection.ranges.every(range =>
    isFullyVeiled(state.doc, range.$from.pos, range.$to.pos, type),
  );
  if (fully) {
    for (const range of selection.ranges) {
      tr.removeMark(range.$from.pos, range.$to.pos, type);
    }
    return;
  }

  const ranges = selection.ranges.map(range => ({
    from: range.$from.pos,
    to: range.$to.pos,
  }));
  const joined = growingIds(state.doc, ranges);
  const { revealed } = veilStateOf(state);
  const anyHidden = joined.some(joinedId => !revealed.has(joinedId));
  const id =
    (anyHidden ? null : firstInDocument(state.doc, joined)) ?? createVeilId();
  for (const { from, to } of ranges) {
    veilUnveiledRuns(tr, from, to, type, id);
  }
  for (const segment of collectSegments(state.doc)) {
    if (joined.includes(segment.id) && segment.id !== id) {
      tr.addMark(segment.from, segment.to, type.create({ id }));
    }
  }
  if (!anyHidden) tr.setMeta(veilKey, revealMeta([id]));
}
