import { LOTUS_METRICS } from "./lotusLayout";

export function matchSpaces<T>(
  spaces: readonly T[],
  query: string,
  label: (space: T) => string,
): T[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...spaces];
  return spaces.filter(space => label(space).toLowerCase().includes(needle));
}

export function spaceItems(count: number, showAll: boolean): number[] {
  const rows = Math.ceil(count / 2);
  const items = Array.from({ length: rows }, () => LOTUS_METRICS.tileRow);
  if (!showAll) return items;
  if (items.length === 0) return [LOTUS_METRICS.allMemories];
  items[0] += LOTUS_METRICS.allMemories;
  return items;
}

export function visibleSpaceCount(items: number, total: number): number {
  return Math.min(total, items * 2);
}

export function allRowVisible(items: number, showAll: boolean): boolean {
  return showAll && items > 0;
}
