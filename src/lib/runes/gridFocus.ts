export type TileRect = {
  id: string;
  left: number;
  top: number;
  width: number;
  height: number;
};

export type FocusMove = "up" | "down" | "left" | "right" | "first" | "last";

const SAME_COLUMN_OVERLAP = 0.5;

function centerX(rect: TileRect): number {
  return rect.left + rect.width / 2;
}

function centerY(rect: TileRect): number {
  return rect.top + rect.height / 2;
}

function sharesColumn(a: TileRect, b: TileRect): boolean {
  const overlap =
    Math.min(a.left + a.width, b.left + b.width) - Math.max(a.left, b.left);
  return overlap >= Math.min(a.width, b.width) * SAME_COLUMN_OVERLAP;
}

function nearest(
  candidates: TileRect[],
  distance: (rect: TileRect) => number,
): TileRect | null {
  let best: TileRect | null = null;
  let bestDistance = Infinity;
  for (const candidate of candidates) {
    const candidateDistance = distance(candidate);
    if (candidateDistance < bestDistance) {
      best = candidate;
      bestDistance = candidateDistance;
    }
  }
  return best;
}

function neighbourInColumn(
  rects: TileRect[],
  from: TileRect,
  below: boolean,
): TileRect | null {
  const candidates = rects.filter(
    rect =>
      rect.id !== from.id &&
      sharesColumn(rect, from) &&
      (below ? centerY(rect) > centerY(from) : centerY(rect) < centerY(from)),
  );
  return nearest(candidates, rect => Math.abs(centerY(rect) - centerY(from)));
}

function neighbourAcrossColumns(
  rects: TileRect[],
  from: TileRect,
  toRight: boolean,
): TileRect | null {
  const candidates = rects.filter(
    rect =>
      rect.id !== from.id &&
      !sharesColumn(rect, from) &&
      (toRight ? centerX(rect) > centerX(from) : centerX(rect) < centerX(from)),
  );
  const horizontal = (rect: TileRect) =>
    Math.abs(centerX(rect) - centerX(from));
  const nearestColumn = nearest(candidates, horizontal);
  if (!nearestColumn) return null;
  const sameColumnAsNearest = candidates.filter(rect =>
    sharesColumn(rect, nearestColumn),
  );
  return nearest(sameColumnAsNearest, rect =>
    Math.abs(centerY(rect) - centerY(from)),
  );
}

export function visualOrder(rects: TileRect[]): string[] {
  return [...rects]
    .sort((a, b) => a.top - b.top || a.left - b.left)
    .map(rect => rect.id);
}

export function neighbourOf(
  rects: TileRect[],
  fromId: string,
  move: FocusMove,
): string | null {
  const order = visualOrder(rects);
  if (move === "first") return order[0] ?? null;
  if (move === "last") return order[order.length - 1] ?? null;
  const from = rects.find(rect => rect.id === fromId);
  if (!from) return null;
  const target =
    move === "up" || move === "down"
      ? neighbourInColumn(rects, from, move === "down")
      : neighbourAcrossColumns(rects, from, move === "right");
  return target?.id ?? null;
}

export function focusMoveFor(event: {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}): FocusMove | null {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
    return null;
  }
  switch (event.key) {
    case "ArrowUp":
      return "up";
    case "ArrowDown":
      return "down";
    case "ArrowLeft":
      return "left";
    case "ArrowRight":
      return "right";
    case "Home":
      return "first";
    case "End":
      return "last";
    default:
      return null;
  }
}
