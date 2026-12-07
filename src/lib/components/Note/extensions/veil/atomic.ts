import { TextSelection, type Selection } from "@tiptap/pm/state";
import type { VeilSegment } from "./segments";

function strictlyInside(position: number, segment: VeilSegment): boolean {
  return position > segment.from && position < segment.to;
}

export function normalizeSelection(
  selection: Selection,
  hidden: VeilSegment[],
  previousHead: number,
): TextSelection | null {
  if (!(selection instanceof TextSelection) || hidden.length === 0) {
    return null;
  }
  const { anchor, head } = selection;
  const doc = selection.$head.doc;

  if (anchor === head) {
    const inside = hidden.find(segment => strictlyInside(head, segment));
    if (!inside) return null;
    const forward = head > previousHead;
    const backward = head < previousHead;
    const toStart =
      backward || (!forward && head - inside.from < inside.to - head);
    return TextSelection.create(doc, toStart ? inside.from : inside.to);
  }

  const from = Math.min(anchor, head);
  const to = Math.max(anchor, head);
  const start =
    hidden.find(segment => strictlyInside(from, segment))?.from ?? from;
  const end = hidden.find(segment => strictlyInside(to, segment))?.to ?? to;
  if (start === from && end === to) return null;
  return anchor === from
    ? TextSelection.create(doc, start, end)
    : TextSelection.create(doc, end, start);
}

export function jumpOver(
  selection: Selection,
  hidden: VeilSegment[],
  direction: 1 | -1,
  extend: boolean,
): TextSelection | null {
  if (!(selection instanceof TextSelection)) return null;
  if (!extend && !selection.empty) return null;
  const head = selection.head;
  const segment = hidden.find(
    candidate => (direction > 0 ? candidate.from : candidate.to) === head,
  );
  if (!segment) return null;
  const target = direction > 0 ? segment.to : segment.from;
  return TextSelection.create(
    selection.$head.doc,
    extend ? selection.anchor : target,
    target,
  );
}

export function selectBeforeDelete(
  selection: Selection,
  hidden: VeilSegment[],
  direction: 1 | -1,
): TextSelection | null {
  if (!(selection instanceof TextSelection) || !selection.empty) return null;
  const segment = hidden.find(
    candidate =>
      (direction < 0 ? candidate.to : candidate.from) === selection.head,
  );
  if (!segment) return null;
  return TextSelection.create(selection.$head.doc, segment.from, segment.to);
}

export function coveredSegment(
  selection: Selection,
  hidden: VeilSegment[],
): VeilSegment | null {
  if (!(selection instanceof TextSelection) || selection.empty) return null;
  return (
    hidden.find(
      segment => segment.from === selection.from && segment.to === selection.to,
    ) ?? null
  );
}

export function isCovered(selection: Selection, segment: VeilSegment): boolean {
  return (
    !selection.empty &&
    selection.from <= segment.from &&
    selection.to >= segment.to
  );
}
