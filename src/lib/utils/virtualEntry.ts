import type { Memory } from "$types";
import type { MemoryIndexRow } from "$lib/db";
import type { VirtualEntry } from "$lib/runes/virtualMasonry.svelte";
import { mediaRatio } from "$lib/components/MemoryCard/mediaProps";

function hasPicture(type: string): boolean {
  return type === "image" || type === "video";
}

export function virtualEntryOf(memory: Memory): VirtualEntry {
  return {
    id: memory.id,
    version: `${memory.updated_at}|${memory.is_pinned ?? 0}|${memory.attachments?.length ?? 0}`,
    kind: memory.type,
    aspect: hasPicture(memory.type) ? Number(mediaRatio(memory)) : null,
  };
}

export function virtualEntryOfIndexRow(row: MemoryIndexRow): VirtualEntry {
  return {
    id: row.id,
    version: `${row.updated_at}|${row.is_pinned ?? 0}|${row.attachment_count}`,
    kind: row.type,
    aspect: hasPicture(row.type)
      ? Number(
          mediaRatio({
            attachments: [{ width: row.width, height: row.height }],
          } as Pick<Memory, "attachments">),
        )
      : null,
  };
}
