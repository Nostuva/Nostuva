export interface Resolved<T = unknown> {
  rows: T[];
  key: string;
  typedKey: string;
}

export const NO_ROWS: never[] = [];

export function keptAfter<T>(kept: T[], resolved: Resolved<T>): T[] {
  const { rows, key, typedKey } = resolved;
  if (key === "") return NO_ROWS;
  if (rows.length > 0) return rows;
  return key === typedKey ? NO_ROWS : kept;
}

export function rowsToShow<T>(
  kept: T[],
  resolved: Resolved<T>,
  releasedKey: string | null,
): T[] {
  const { rows, key, typedKey } = resolved;
  if (rows.length > 0 || key === "" || typedKey === "") return rows;
  if (key === typedKey || releasedKey === key) return rows;
  return kept.length > 0 ? kept : rows;
}
