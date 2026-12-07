export const FIRST_MOUNT_MIN = 12;
export const ROW_ESTIMATE_PX = 180;
export const RESTORE_MARGIN = 40;
export const FIRST_CHUNK = 8;
export const CHUNK_BUDGET_MS = 100;
export const CHUNK_MIN = 24;
export const CHUNK_MAX = 120;
export const CHUNK_SHARE = 8;
export function firstMountCount(
  total: number,
  anchorIndex: number,
  columns: number,
  viewportHeight: number,
): number {
  const rows = Math.ceil(viewportHeight / ROW_ESTIMATE_PX) + 1;
  const screenful = Math.max(FIRST_MOUNT_MIN, Math.max(columns, 1) * rows);
  const wanted =
    anchorIndex >= 0
      ? Math.max(screenful, anchorIndex + RESTORE_MARGIN)
      : screenful;
  return Math.min(total, wanted);
}

export function nextChunkSize(
  mounted: number,
  previous: number,
  mountMs: number,
): number {
  const proportional = Math.floor(mounted / CHUNK_SHARE);
  const perCardMs = mountMs / Math.max(previous, 1);
  const affordable =
    perCardMs > 0 ? Math.floor(CHUNK_BUDGET_MS / perCardMs) : CHUNK_MAX;
  return Math.max(CHUNK_MIN, Math.min(proportional, affordable, CHUNK_MAX));
}

export function followTotal(
  mounted: number,
  previousTotal: number,
  total: number,
  floor: number,
): number {
  if (mounted < previousTotal) return mounted;
  const room = previousTotal === 0 ? floor : CHUNK_MAX;
  return Math.min(total, mounted + room);
}
