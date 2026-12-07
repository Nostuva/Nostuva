import { getMemoryWithAttachments } from "$lib/db";
import { library } from "$lib/library/library.svelte";
import { warn } from "@tauri-apps/plugin-log";
import type { Memory } from "$types";

interface PublishedRow {
  row: Memory;
  fetchedAt: number;
}

let published = $state.raw(new Map<string, PublishedRow>());

export function publishMemoryRow(memory: Memory, fetchedAt: number) {
  library.publish(memory);
  published = new Map(published).set(memory.id, {
    row: { ...memory, colors: undefined },
    fetchedAt,
  });
}

export async function refreshMemoryRow(id: string) {
  const fetchedAt = Date.now();
  try {
    const memory = await getMemoryWithAttachments(id);
    if (memory) publishMemoryRow(memory, fetchedAt);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Could not refresh the list row of [${id}]: ${message}`);
  }
}

export function withPublishedRows<T extends Memory>(
  rows: T[],
  loadedAt: number,
): T[] {
  if (published.size === 0) return rows;
  let changed = false;
  const merged = rows.map(row => {
    const newer = published.get(row.id);
    if (!newer || newer.fetchedAt < loadedAt) return row;
    changed = true;
    return { ...row, ...newer.row };
  });
  return changed ? merged : rows;
}

export function dropRowsOlderThan(loadedAt: number) {
  const current = [...published].filter(
    ([, { fetchedAt }]) => fetchedAt >= loadedAt,
  );
  if (current.length === published.size) return;
  published = new Map(current);
}
