export function dashboardMemories<T extends { id: string }>(
  rows: T[],
  hiddenIds: string[],
  searching: boolean,
  spaceId?: string | null,
): T[] {
  if (searching || spaceId || hiddenIds.length === 0) return rows;
  const hidden = new Set(hiddenIds);
  return rows.filter(row => !hidden.has(row.id));
}
