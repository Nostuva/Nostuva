import type { Rect } from "./types";

export interface Tile<N = HTMLElement> {
  id: string;
  rect: Rect;
  wrap: N;
  node: N;
  ghost?: N;
}

export const MAX_LIFTED = 28;
const MIN_WIDTH = 40;
const MIN_HEIGHT = 24;
const MIN_VISIBLE_SHARE = 0.55;

export function visibleShare(
  box: { left: number; top: number; right: number; bottom: number },
  viewport: { w: number; h: number },
) {
  const w = Math.max(
    0,
    Math.min(box.right, viewport.w) - Math.max(box.left, 0),
  );
  const h = Math.max(
    0,
    Math.min(box.bottom, viewport.h) - Math.max(box.top, 0),
  );
  const area = Math.max(1, (box.right - box.left) * (box.bottom - box.top));
  return (w * h) / area;
}

export function isLiftable(rect: Rect, share: number) {
  return (
    rect.w >= MIN_WIDTH && rect.h >= MIN_HEIGHT && share >= MIN_VISIBLE_SHARE
  );
}

export function nearestToCentre<T extends { rect: Rect }>(
  tiles: T[],
  viewport: { w: number; h: number },
  max = MAX_LIFTED,
): T[] {
  const away = (tile: T) =>
    Math.hypot(
      tile.rect.x + tile.rect.w / 2 - viewport.w / 2,
      tile.rect.y + tile.rect.h / 2 - viewport.h / 2,
    );
  return [...tiles].sort((a, b) => away(a) - away(b)).slice(0, max);
}

export function pairById<T extends { id: string }>(
  tiles: T[],
  ids: Iterable<string>,
): Map<string, T> {
  const wanted = new Set(ids);
  const out = new Map<string, T>();
  for (const tile of tiles) {
    if (wanted.has(tile.id) && !out.has(tile.id)) out.set(tile.id, tile);
  }
  return out;
}
