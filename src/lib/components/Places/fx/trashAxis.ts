export const LIFE_DAYS = 30;

const CARD_WIDTH = 150;
const LABEL_HEIGHT = 24;
const LABEL_MIN_WIDTH = 80;
const CARD_GAP = 14;
const END_LABEL_GAP = 8;
const FIELD_EDGE = 6;
const ALONG_STEP = 9;
const ALONG_REACH = 190;
const SIDE_STEP = 34;
const SIDE_FIRST = 26;
const SIDE_TIERS = 6;
const OFF_SIDE_COST = 46;
const SIDE_COST = 0.9;
const ALONG_COST = 1;
const BACKWARD_COST = 3;
const TICK_LABEL_OFFSET = 19;
const TICKS = [0, 0.25, 0.5, 0.75, 1];

export interface TrashEntry {
  id: string;
  days: number;
  height: number;
}

export interface AxisSlot {
  position: number;
  side: 1 | -1;
  offset: number;
}

export interface AxisGeometry {
  from: readonly [number, number];
  to: readonly [number, number];
  width: number;
  height: number;
  unit: number;
}

interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v));

export function depthOf(days: number) {
  return 0.2 + 0.7 * Math.pow(clamp(days / LIFE_DAYS), 0.8);
}

export function cardScale(days: number, unit: number) {
  return unit * (0.36 + 0.62 * Math.min(1.3, depthOf(days)));
}

function overlaps(a: Box, b: Box, gap: number) {
  return (
    a.x0 < b.x1 + gap &&
    b.x0 < a.x1 + gap &&
    a.y0 < b.y1 + gap &&
    b.y0 < a.y1 + gap
  );
}

function cardBox(cx: number, cy: number, entry: TrashEntry, unit: number): Box {
  const scale = cardScale(entry.days, unit);
  const width = Math.max(CARD_WIDTH * scale, LABEL_MIN_WIDTH * scale);
  const height = entry.height * scale;
  return {
    x0: cx - width / 2,
    x1: cx + width / 2,
    y0: cy - height / 2,
    y1: cy + height / 2 + LABEL_HEIGHT * scale,
  };
}

function around(x: number, y: number, w: number, h: number): Box {
  return { x0: x - w / 2, x1: x + w / 2, y0: y - h / 2, y1: y + h / 2 };
}

function bitReversed<T>(items: readonly T[]): T[] {
  let bits = 0;
  while (1 << bits < items.length) bits++;
  const order: T[] = [];
  for (let i = 0; i < 1 << bits; i++) {
    let mirrored = 0;
    for (let b = 0; b < bits; b++) mirrored |= ((i >> b) & 1) << (bits - 1 - b);
    if (mirrored < items.length) order.push(items[mirrored]);
  }
  return order;
}

export function spreadOrder<T>(items: readonly T[]): T[] {
  if (items.length < 3) return [...items];
  const [first, ...rest] = bitReversed(items.slice(0, -1));
  return [first, items[items.length - 1], ...rest];
}

function spaced<T>(sorted: readonly T[], count: number): T[] {
  if (count >= sorted.length) return [...sorted];
  if (count === 1) return [sorted[sorted.length - 1]];
  return Array.from(
    { length: count },
    (_, i) => sorted[Math.round((i * (sorted.length - 1)) / (count - 1))],
  );
}

export function layoutTrashAxis(
  entries: readonly TrashEntry[],
  geometry: AxisGeometry,
): Map<string, AxisSlot> {
  const byPosition = [...entries].sort(
    (a, b) => b.days - a.days || (a.id < b.id ? -1 : 1),
  );
  let low = 0;
  let high = byPosition.length;
  let fitting = new Map<string, AxisSlot>();
  while (low < high) {
    const count = Math.ceil((low + high) / 2);
    const slots = tryPlace(spaced(byPosition, count), geometry);
    if (slots) {
      fitting = slots;
      low = count;
    } else high = count - 1;
  }
  return fitting;
}

function tryPlace(
  entries: readonly TrashEntry[],
  geometry: AxisGeometry,
): Map<string, AxisSlot> | null {
  const { from, to, width, height, unit } = geometry;
  const ax0 = from[0] * width;
  const ay0 = from[1] * height;
  const dx = to[0] * width - ax0;
  const dy = to[1] * height - ay0;
  const length = Math.hypot(dx, dy);
  const along = [dx / length, dy / length];
  const normal = [-along[1], along[0]];
  const obstacles: Box[] = TICKS.map(share =>
    around(
      ax0 + dx * share + normal[0] * TICK_LABEL_OFFSET,
      ay0 + dy * share + normal[1] * TICK_LABEL_OFFSET,
      share === 0 ? 58 : 22,
      20,
    ),
  );
  const bounds: Box = {
    x0: FIELD_EDGE,
    y0: FIELD_EDGE,
    x1: width - FIELD_EDGE,
    y1: height - FIELD_EDGE,
  };
  const step = ALONG_STEP * unit;
  const reach = ALONG_REACH * unit;
  const shifts = Math.floor(reach / step);
  const inOrder = [...entries].sort(
    (a, b) => b.days - a.days || (a.id < b.id ? -1 : 1),
  );

  const placed: Box[] = [];
  const slots = new Map<string, AxisSlot>();
  let floor = 0;
  for (const [rank, entry] of inOrder.entries()) {
    const prefer: 1 | -1 = rank % 2 ? 1 : -1;
    const wanted = clamp(1 - entry.days / LIFE_DAYS) * length;
    let best: {
      cost: number;
      at: number;
      side: 1 | -1;
      offset: number;
      box: Box;
    } | null = null;
    for (let k = 0; k <= shifts * 2; k++) {
      const shift = (k % 2 ? 1 : -1) * Math.ceil(k / 2) * step;
      const at = wanted + shift;
      if (at < 0 || at > length) continue;
      for (let tier = 0; tier < SIDE_TIERS; tier++) {
        const offset = (SIDE_FIRST + tier * SIDE_STEP) * unit;
        for (const side of [prefer, prefer === 1 ? -1 : 1] as const) {
          const cost =
            Math.abs(shift) * ALONG_COST +
            Math.max(0, floor - at) * BACKWARD_COST +
            offset * SIDE_COST +
            (side === prefer ? 0 : OFF_SIDE_COST * unit);
          if (best && cost >= best.cost) continue;
          const box = cardBox(
            ax0 + along[0] * at + normal[0] * side * offset,
            ay0 + along[1] * at + normal[1] * side * offset,
            entry,
            unit,
          );
          if (
            box.x0 < bounds.x0 ||
            box.x1 > bounds.x1 ||
            box.y0 < bounds.y0 ||
            box.y1 > bounds.y1
          )
            continue;
          if (placed.some(other => overlaps(box, other, CARD_GAP * unit)))
            continue;
          if (obstacles.some(other => overlaps(box, other, END_LABEL_GAP)))
            continue;
          best = { cost, at, side, offset, box };
        }
      }
    }
    if (!best) return null;
    floor = best.at;
    placed.push(best.box);
    slots.set(entry.id, {
      position: best.at / length,
      side: best.side,
      offset: best.offset,
    });
  }
  return slots;
}
