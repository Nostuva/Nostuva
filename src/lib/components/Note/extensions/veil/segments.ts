import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import { VEIL_MARK } from "./constants";

export interface VeilSegment {
  id: string;
  from: number;
  to: number;
}

export function veilIdOf(node: ProseMirrorNode): string | null {
  const mark = node.marks.find(candidate => candidate.type.name === VEIL_MARK);
  return mark ? String(mark.attrs.id) : null;
}

export function collectSegments(doc: ProseMirrorNode): VeilSegment[] {
  if (!doc.type.schema.marks[VEIL_MARK]) return [];
  const segments: VeilSegment[] = [];
  doc.descendants((node, position) => {
    if (!node.isTextblock) return true;
    let open: VeilSegment | null = null;
    node.forEach((child, offset) => {
      const id = veilIdOf(child);
      const start = position + 1 + offset;
      if (id === null) {
        open = null;
        return;
      }
      if (open && open.id === id && open.to === start) {
        open.to = start + child.nodeSize;
        return;
      }
      open = { id, from: start, to: start + child.nodeSize };
      segments.push(open);
    });
    return false;
  });
  return segments;
}

export function segmentsOf(segments: VeilSegment[], id: string): VeilSegment[] {
  return segments.filter(segment => segment.id === id);
}
