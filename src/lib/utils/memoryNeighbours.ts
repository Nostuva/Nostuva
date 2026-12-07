export type ListSource = "dashboard" | "space" | "vault" | "trash";

export interface MemoryList {
  source: ListSource;
  url: string;
  ids: string[];
}

export type Direction = -1 | 1;

export interface Neighbours {
  previous: string | null;
  next: string | null;
}

export function neighbourOf(
  ids: readonly string[],
  currentId: string,
  direction: Direction,
): string | null {
  const index = ids.indexOf(currentId);
  if (index === -1) return null;
  return ids[index + direction] ?? null;
}

export const LIST_SOURCES_OF_PLAIN_MEMORIES: readonly ListSource[] = [
  "dashboard",
  "space",
  "trash",
];

export function dashboardList(ids: readonly string[]): MemoryList {
  return { source: "dashboard", url: "/", ids: [...ids] };
}

export function resolveMemoryList(
  recalled: MemoryList | null,
  currentId: string,
  fallback: MemoryList | null,
  accepts: readonly ListSource[] = LIST_SOURCES_OF_PLAIN_MEMORIES,
): MemoryList | null {
  if (
    recalled &&
    accepts.includes(recalled.source) &&
    recalled.ids.includes(currentId)
  )
    return recalled;
  return fallback?.ids.includes(currentId) ? fallback : null;
}

export function neighboursIn(
  list: MemoryList | null,
  currentId: string,
): Neighbours {
  if (!list) return { previous: null, next: null };
  return {
    previous: neighbourOf(list.ids, currentId, -1),
    next: neighbourOf(list.ids, currentId, 1),
  };
}
