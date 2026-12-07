export const MIN_COLUMNS = 2;
export const MAX_COLUMNS = 10;
export const MIN_WIDTH = 25;
export const MAX_WIDTH = 75;
export const COLUMN_FLOOR_PX = 150;
export const SNAP_DISTANCE = 4;
export const SNAP_DISTANCE_MANY = 1.5;

const WIDE_SHARE_UP_TO = 3;

export function minWidthFor(count: number): number {
  return count <= WIDE_SHARE_UP_TO ? MIN_WIDTH : Math.floor(5000 / count) / 100;
}

export function snapDistanceFor(count: number): number {
  return count <= WIDE_SHARE_UP_TO ? SNAP_DISTANCE : SNAP_DISTANCE_MANY;
}

const SUM_TOLERANCE = 0.5;
const EDGE_TOLERANCE = 1e-6;

function round(value: number): number {
  return Math.round(value * 100) / 100;
}

function sum(values: readonly number[]): number {
  return values.reduce((total, value) => total + value, 0);
}

export function equalWidths(count: number): number[] {
  const share = round(100 / count);
  const widths = new Array<number>(count).fill(share);
  widths[count - 1] = round(100 - share * (count - 1));
  return widths;
}

export const TWO_COLUMN_PRESETS: readonly (readonly number[])[] = [
  [50, 50],
  [66.67, 33.33],
  [33.33, 66.67],
];

export function presetBoundaries(count: number, index: number): number[] {
  if (count === 2) return [33.33, 50, 66.67];
  return [round((100 / count) * (index + 1))];
}

export function isValidColumnCount(count: unknown): count is number {
  return (
    typeof count === "number" &&
    Number.isInteger(count) &&
    count >= MIN_COLUMNS &&
    count <= MAX_COLUMNS
  );
}

export function normalizeWidths(
  widths: unknown,
  count: number,
): number[] | null {
  if (!Array.isArray(widths) || widths.length !== count) return null;
  if (!widths.every(value => typeof value === "number")) return null;
  const values = widths as number[];
  if (!values.every(Number.isFinite)) return null;
  const floor = minWidthFor(count);
  if (
    values.some(
      value =>
        value < floor - EDGE_TOLERANCE || value > MAX_WIDTH + EDGE_TOLERANCE,
    )
  ) {
    return null;
  }
  const total = sum(values);
  if (Math.abs(total - 100) > SUM_TOLERANCE) return null;

  const scaled = values.map(value => round((value * 100) / total));
  const widest = scaled.indexOf(Math.max(...scaled));
  scaled[widest] = round(scaled[widest] + (100 - sum(scaled)));
  return scaled;
}

export function widthsAfterRemoving(
  widths: readonly number[],
  index: number,
): number[] {
  const remaining = widths.filter((_, position) => position !== index);
  const total = sum(remaining);
  const scaled = remaining.map(value => (value * 100) / total);
  return settle(clampToFloor(scaled, minWidthFor(remaining.length)));
}

export function boundariesOf(widths: readonly number[]): number[] {
  const boundaries: number[] = [];
  let running = 0;
  for (let index = 0; index < widths.length - 1; index += 1) {
    running += widths[index];
    boundaries.push(round(running));
  }
  return boundaries;
}

function widthsFromBoundaries(boundaries: readonly number[]): number[] {
  const widths: number[] = [];
  let previous = 0;
  for (const boundary of boundaries) {
    widths.push(round(boundary - previous));
    previous = boundary;
  }
  widths.push(round(100 - previous));
  return widths;
}

export function boundaryLimits(
  widths: readonly number[],
  index: number,
): { low: number; high: number } {
  const boundaries = boundariesOf(widths);
  const before = index > 0 ? boundaries[index - 1] : 0;
  const after = index + 1 < boundaries.length ? boundaries[index + 1] : 100;
  const floor = minWidthFor(widths.length);
  return {
    low: Math.max(before + floor, after - MAX_WIDTH),
    high: Math.min(after - floor, before + MAX_WIDTH),
  };
}

export function dragBoundary(
  widths: readonly number[],
  index: number,
  position: number,
  options: { snap?: boolean } = {},
): number[] {
  const { low, high } = boundaryLimits(widths, index);
  let target = Math.min(high, Math.max(low, position));

  if (options.snap !== false) {
    const nearest = presetBoundaries(widths.length, index)
      .filter(candidate => candidate >= low && candidate <= high)
      .map(candidate => ({
        candidate,
        distance: Math.abs(candidate - target),
      }))
      .filter(({ distance }) => distance <= snapDistanceFor(widths.length))
      .sort((left, right) => left.distance - right.distance)[0];
    if (nearest) target = nearest.candidate;
  }

  const boundaries = boundariesOf(widths);
  boundaries[index] = round(target);
  const next = widthsFromBoundaries(boundaries);
  const equal = equalWidths(next.length);
  return next.every(
    (value, position) => Math.abs(value - equal[position]) < 0.02,
  )
    ? equal
    : next;
}

export function sameWidths(
  left: readonly number[],
  right: readonly number[],
): boolean {
  return (
    left.length === right.length &&
    left.every((value, index) => Math.abs(value - right[index]) < 0.005)
  );
}

export function widthsTemplate(widths: readonly number[]): string {
  const narrowest = Math.min(...widths);
  return widths
    .map(
      value =>
        `minmax(calc(var(--columns-floor, ${COLUMN_FLOOR_PX}px) * ${round(value / narrowest)}), ${value}fr)`,
    )
    .join(" ");
}

function clampToFloor(
  widths: readonly number[],
  floor: number,
  fixed = -1,
  total = 100,
): number[] {
  const result = [...widths];
  const pinned = new Set<number>(fixed >= 0 ? [fixed] : []);
  for (let pass = 0; pass < widths.length; pass += 1) {
    const low = result.findIndex(
      (value, index) => !pinned.has(index) && value < floor,
    );
    if (low < 0) break;
    pinned.add(low);
    result[low] = floor;
    const free = result.flatMap((_, index) =>
      pinned.has(index) ? [] : [index],
    );
    if (free.length === 0) break;
    const pinnedTotal = [...pinned].reduce(
      (total, index) => total + result[index],
      0,
    );
    const freeTotal = free.reduce((total, index) => total + result[index], 0);
    for (const index of free) {
      result[index] = (result[index] * (total - pinnedTotal)) / freeTotal;
    }
  }
  return result;
}

function settle(
  widths: readonly number[],
  fixed: number | readonly number[] = -1,
): number[] {
  const kept = new Set<number>(typeof fixed === "number" ? [fixed] : fixed);
  const floor = Math.round(minWidthFor(widths.length) * 100);
  const cents = widths.map(value => Math.round(value * 100));
  const free = cents.flatMap((_, index) => (kept.has(index) ? [] : [index]));
  let drift = 10000 - cents.reduce((total, value) => total + value, 0);
  const step = Math.sign(drift);
  while (drift !== 0) {
    const room = free.filter(index =>
      step < 0 ? cents[index] > floor : cents[index] < MAX_WIDTH * 100,
    );
    const target = (room.length > 0 ? room : free).reduce((best, next) =>
      cents[next] >= cents[best] ? next : best,
    );
    cents[target] += step;
    drift -= step;
  }
  return cents.map(value => value / 100);
}

function resizeAmongFollowing(
  widths: readonly number[],
  index: number,
  next: number,
  floor: number,
): number[] | null {
  const following = widths.length - index - 1;
  if (following === 0) return null;
  const before = sum(widths.slice(0, index));
  const room = 100 - before - next;
  const afterTotal = sum(widths.slice(index + 1));
  if (room < floor * following || room > MAX_WIDTH * following) return null;
  const scaled = widths.map((value, position) => {
    if (position < index) return value;
    return position === index ? next : (value * room) / afterTotal;
  });
  const clamped = clampToFloor(scaled.slice(index + 1), floor, -1, room);
  if (clamped.some(value => value > MAX_WIDTH)) return null;
  const head = scaled.slice(0, index + 1);
  const fixed = head.map((_, position) => position);
  return settle([...head, ...clamped], fixed);
}

export function resizeColumn(
  widths: readonly number[],
  index: number,
  target: number,
): number[] {
  const count = widths.length;
  const floor = minWidthFor(count);
  const ceiling = Math.min(MAX_WIDTH, 100 - (count - 1) * floor);
  const next = Math.min(ceiling, Math.max(floor, target));
  const following = resizeAmongFollowing(widths, index, next, floor);
  if (following) return following;
  const others = sum(widths) - widths[index];
  const remaining = 100 - next;
  const scaled = widths.map((value, position) =>
    position === index ? next : (value * remaining) / others,
  );
  return settle(clampToFloor(scaled, floor, index), index);
}

export function widthsAfterAdding(
  widths: readonly number[],
  insertIndex: number,
): number[] {
  const count = widths.length + 1;
  const share = 100 / count;
  const scaled = widths.map(value => (value * (100 - share)) / 100);
  scaled.splice(insertIndex, 0, share);
  return settle(
    clampToFloor(scaled, minWidthFor(count), insertIndex),
    insertIndex,
  );
}

export function parseWidthsAttribute(raw: string | null): number[] | null {
  if (!raw) return null;
  const values = raw.split(",").map(Number);
  return normalizeWidths(values, values.length);
}
