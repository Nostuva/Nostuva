export const GHOST_GONE_AT = 12;

export interface Point {
  x: number;
  y: number;
}

export function ghostDensity(memories: number): number {
  return Math.min(1, Math.max(0, 1 - memories / GHOST_GONE_AT));
}

export function keptOutlines(total: number, density: number): number {
  return Math.round(total * density);
}

export function nearestIndex(points: readonly Point[], target: Point): number {
  let best = -1;
  let bestDistance = Infinity;
  points.forEach((point, index) => {
    const distance = Math.hypot(point.x - target.x, point.y - target.y);
    if (distance < bestDistance) {
      bestDistance = distance;
      best = index;
    }
  });
  return best;
}
