import type { CounterEntry, CounterMeta } from "$lib/types/counters";

interface CounterSnapshot {
  meta: CounterMeta;
  entries: CounterEntry[];
}

const snapshots = new Map<string, CounterSnapshot>();

export function keepCounterSnapshot(
  memoryId: string,
  meta: CounterMeta,
  entries: CounterEntry[],
) {
  snapshots.set(memoryId, {
    meta,
    entries: meta.kind === "increase_manual" ? entries : [],
  });
}

export function takeCounterSnapshot(memoryId: string) {
  const snapshot = snapshots.get(memoryId) ?? null;
  snapshots.delete(memoryId);
  return snapshot;
}
