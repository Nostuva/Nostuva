import { rubberBand, shouldDismiss } from "./dragGesture";
import type { Direction } from "./memoryNeighbours";

export const SWIPE_SLOP_PX = 10;
export const SCREEN_EDGE_GUARD_PX = 24;
export const PAGE_COMMIT_FRACTION = 0.3;

const HORIZONTAL_RATIO = Math.tan((60 * Math.PI) / 180);

export type SwipeAxis = "pending" | "horizontal" | "vertical";

export function classifyAxis(dx: number, dy: number): SwipeAxis {
  const horizontal = Math.abs(dx);
  const vertical = Math.abs(dy);
  if (Math.max(horizontal, vertical) < SWIPE_SLOP_PX) return "pending";
  return horizontal > vertical * HORIZONTAL_RATIO ? "horizontal" : "vertical";
}

export function startsNearScreenEdge(x: number, screenWidth: number) {
  return x < SCREEN_EDGE_GUARD_PX || x > screenWidth - SCREEN_EDGE_GUARD_PX;
}

export function directionOfSwipe(dx: number): Direction {
  return dx > 0 ? -1 : 1;
}

export function pageOffset(
  dx: number,
  width: number,
  hasNeighbour: boolean,
): number {
  if (hasNeighbour) return Math.max(-width, Math.min(width, dx));
  const resisted = rubberBand(-Math.abs(dx), width);
  return dx < 0 ? resisted : -resisted;
}

export function commitsPage(
  offset: number,
  width: number,
  velocity: number,
): boolean {
  const along = Math.sign(offset);
  return shouldDismiss(
    Math.abs(offset),
    width,
    velocity * along,
    PAGE_COMMIT_FRACTION,
  );
}
