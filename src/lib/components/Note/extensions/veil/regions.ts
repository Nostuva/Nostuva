export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface Piece extends Rect {
  id: string;
  seq: number;
  block: boolean;
  run?: number;
  start?: number;
  edge?: number;
}

interface Row extends Rect {
  ids: Set<string>;
  runs: Set<string>;
  start: number;
  edge: number;
}

export interface Region {
  key: string;
  ids: string[];
  lines: Rect[];
  bounds: Rect;
  block: boolean;
  parts: Piece[];
}

export const SAME_LINE_GAP = 0.55;
export const STACK_GAP = 0.9;
export const BRIDGE_GAP = 2.1;
export const BLOCK_GAP = 16;
export const PAD_X = 2;
export const PAD_Y = 1;

const SAME_LINE_OVERLAP = 0.5;

export function right(rect: Rect): number {
  return rect.left + rect.width;
}

export function bottom(rect: Rect): number {
  return rect.top + rect.height;
}

function overlapX(a: Rect, b: Rect): number {
  return Math.min(right(a), right(b)) - Math.max(a.left, b.left);
}

function overlapY(a: Rect, b: Rect): number {
  return Math.min(bottom(a), bottom(b)) - Math.max(a.top, b.top);
}

function gapX(a: Rect, b: Rect): number {
  return Math.max(0, a.left - right(b), b.left - right(a));
}

function gapY(a: Rect, b: Rect): number {
  return Math.max(0, a.top - bottom(b), b.top - bottom(a));
}

export function sameLine(a: Rect, b: Rect): boolean {
  return overlapY(a, b) >= SAME_LINE_OVERLAP * Math.min(a.height, b.height);
}

export function linked(a: Piece, b: Piece): boolean {
  if (a.block || b.block) {
    if (overlapX(a, b) > 0) return gapY(a, b) <= BLOCK_GAP;
    if (overlapY(a, b) > 0) return gapX(a, b) <= BLOCK_GAP;
    return false;
  }
  const line = Math.max(a.height, b.height);
  if (sameLine(a, b)) return gapX(a, b) <= line * SAME_LINE_GAP;
  const kin = a.id === b.id && (a.run ?? 0) === (b.run ?? 0);
  return (
    gapY(a, b) <= line * (kin ? BRIDGE_GAP : STACK_GAP) &&
    (kin || overlapX(a, b) > 0)
  );
}

export function inflate(rect: Rect, x = PAD_X, y = PAD_Y): Rect {
  return {
    left: rect.left - x,
    top: rect.top - y,
    width: rect.width + x * 2,
    height: rect.height + y * 2,
  };
}

function join(a: Rect, b: Rect): Rect {
  const left = Math.min(a.left, b.left);
  const top = Math.min(a.top, b.top);
  return {
    left,
    top,
    width: Math.max(right(a), right(b)) - left,
    height: Math.max(bottom(a), bottom(b)) - top,
  };
}

function runKey(piece: Piece): string {
  return `${piece.id}#${piece.run ?? 0}`;
}

function rowsOf(pieces: Piece[]): Row[] {
  const rows: Row[] = [];
  const sorted = [...pieces].sort((a, b) => a.top - b.top || a.left - b.left);
  for (const piece of sorted) {
    const row = rows.find(
      candidate =>
        sameLine(candidate, piece) && overlapX(candidate, piece) >= 0,
    );
    if (row) {
      Object.assign(row, join(row, piece));
      row.ids.add(piece.id);
      row.runs.add(runKey(piece));
      row.start = Math.min(row.start, piece.start ?? Infinity);
      row.edge = Math.max(row.edge, piece.edge ?? -Infinity);
    } else {
      rows.push({
        left: piece.left,
        top: piece.top,
        width: piece.width,
        height: piece.height,
        ids: new Set([piece.id]),
        runs: new Set([runKey(piece)]),
        start: piece.start ?? Infinity,
        edge: piece.edge ?? -Infinity,
      });
    }
  }
  return rows.sort((a, b) => a.top - b.top || a.left - b.left);
}

function shares(a: Row, b: Row): boolean {
  for (const key of a.runs) if (b.runs.has(key)) return true;
  return false;
}

function continues(a: Row, b: Row): boolean {
  if (sameLine(a, b) || b.top < a.top) return false;
  const kin = shares(a, b);
  const line = Math.max(a.height, b.height);
  return (
    gapY(a, b) <= line * (kin ? BRIDGE_GAP : STACK_GAP) &&
    (kin || overlapX(a, b) > 0)
  );
}

function lineMates(rows: Row[], index: number): Row[] {
  const row = rows[index];
  const mates: Row[] = [];
  for (let at = index + 1; at < rows.length; at += 1) {
    if (rows[at].top - row.top >= row.height) break;
    if (sameLine(row, rows[at])) mates.push(rows[at]);
  }
  for (let at = index - 1; at >= 0; at -= 1) {
    if (row.top - rows[at].top >= Math.max(row.height, rows[at].height)) break;
    if (sameLine(row, rows[at])) mates.push(rows[at]);
  }
  return mates;
}

function nextLine(rows: Row[], index: number): number {
  for (let at = index + 1; at < rows.length; at += 1) {
    if (!sameLine(rows[index], rows[at])) return at;
  }
  return -1;
}

function closeSeams(rows: Row[]): Rect[] {
  const grown = rows.map(({ left, top, width, height }) => ({
    left,
    top,
    width,
    height,
  }));
  rows.forEach((row, index) => {
    const below = nextLine(rows, index);
    if (below < 0 || !continues(row, rows[below])) return;
    grown[index].height = Math.max(
      grown[index].height,
      rows[below].top - row.top,
    );
    if (!shares(row, rows[below])) return;
    if (
      Number.isFinite(row.edge) &&
      lineMates(rows, index).every(mate => mate.left <= row.left)
    ) {
      grown[index].width = Math.max(grown[index].width, row.edge - row.left);
    }
    if (
      Number.isFinite(rows[below].start) &&
      lineMates(rows, below).every(mate => mate.left >= rows[below].left)
    ) {
      const left = Math.min(grown[below].left, rows[below].start);
      grown[below].width += grown[below].left - left;
      grown[below].left = left;
    }
  });
  return grown;
}

export function touches(a: Rect, b: Rect): boolean {
  return overlapX(a, b) > 0 && overlapY(a, b) > 0;
}

export const VIEW_REACH = 1;

export interface ViewInput {
  origin: { left: number; top: number };
  scroll: { left: number; top: number };
  viewport: { width: number; height: number };
  size: { width: number; height: number };
  reach?: number;
}

export function viewWindow({
  origin,
  scroll,
  viewport,
  size,
  reach = VIEW_REACH,
}: ViewInput): Rect {
  const reachX = viewport.width * reach;
  const reachY = viewport.height * reach;
  const clampTo = (value: number, limit: number) =>
    Math.min(limit, Math.max(0, value));
  const left = clampTo(scroll.left - origin.left - reachX, size.width);
  const top = clampTo(scroll.top - origin.top - reachY, size.height);
  const far = clampTo(
    scroll.left - origin.left + viewport.width + reachX,
    size.width,
  );
  const low = clampTo(
    scroll.top - origin.top + viewport.height + reachY,
    size.height,
  );
  return { left, top, width: far - left, height: low - top };
}

export const MAX_SETTLE_PASSES = 30;

export function settleStep(
  changed: boolean,
  passes: number,
): { remeasure: boolean; passes: number } {
  if (!changed) return { remeasure: false, passes: 0 };
  return {
    remeasure: passes < MAX_SETTLE_PASSES,
    passes: passes + 1,
  };
}

export function takeTouching(runs: Iterable<Rect>, pieces: Rect[]): Rect[] {
  const taken: Rect[] = [];
  for (const run of runs) {
    if (!pieces.some(piece => touches(piece, run))) break;
    taken.push(run);
  }
  return taken;
}

function boundsOf(rects: Rect[]): Rect {
  return rects.reduce((total, rect) => join(total, rect));
}

function subtract(rect: Rect, cut: Rect): Rect[] {
  if (overlapX(rect, cut) <= 0 || overlapY(rect, cut) <= 0) return [rect];
  const cutLeft = Math.max(rect.left, cut.left);
  const cutTop = Math.max(rect.top, cut.top);
  const cutRight = Math.min(right(rect), right(cut));
  const cutBottom = Math.min(bottom(rect), bottom(cut));
  const fragments: Rect[] = [];
  if (cutTop > rect.top) {
    fragments.push({
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: cutTop - rect.top,
    });
  }
  if (cutLeft > rect.left) {
    fragments.push({
      left: rect.left,
      top: cutTop,
      width: cutLeft - rect.left,
      height: cutBottom - cutTop,
    });
  }
  if (cutRight < right(rect)) {
    fragments.push({
      left: cutRight,
      top: cutTop,
      width: right(rect) - cutRight,
      height: cutBottom - cutTop,
    });
  }
  if (cutBottom < bottom(rect)) {
    fragments.push({
      left: rect.left,
      top: cutBottom,
      width: rect.width,
      height: bottom(rect) - cutBottom,
    });
  }
  return fragments;
}

function clipUncovered(lines: Rect[], uncovered: Rect[]): Rect[] {
  return lines.flatMap(line => {
    let fragments = [line];
    for (const cut of uncovered) {
      fragments = fragments.flatMap(fragment => subtract(fragment, cut));
    }
    return fragments;
  });
}

export function buildRegions(
  pieces: Piece[],
  uncovered: Rect[] = [],
): Region[] {
  const parent = pieces.map((_, index) => index);
  function find(index: number): number {
    let root = index;
    while (parent[root] !== root) root = parent[root];
    let walk = index;
    while (parent[walk] !== root) {
      const next = parent[walk];
      parent[walk] = root;
      walk = next;
    }
    return root;
  }
  for (let a = 0; a < pieces.length; a += 1) {
    for (let b = a + 1; b < pieces.length; b += 1) {
      if (linked(pieces[a], pieces[b])) parent[find(b)] = find(a);
    }
  }
  const groups = new Map<number, Piece[]>();
  pieces.forEach((piece, index) => {
    const root = find(index);
    groups.set(root, [...(groups.get(root) ?? []), piece]);
  });
  return [...groups.values()]
    .map(group => regionOf(group, uncovered))
    .filter(region => region.lines.length > 0);
}

export function regionOf(group: Piece[], uncovered: Rect[] = []): Region {
  const lines = clipUncovered(closeSeams(rowsOf(group)), uncovered);
  return {
    key: `${group[0].id}#${group[0].seq}`,
    ids: [...new Set(group.map(piece => piece.id))].sort(),
    lines,
    bounds: boundsOf(lines.length > 0 ? lines : group),
    block: group.every(piece => piece.block),
    parts: group,
  };
}

export function coversPoint(region: Region, x: number, y: number): boolean {
  return region.lines.some(
    line =>
      x >= line.left && x <= right(line) && y >= line.top && y <= bottom(line),
  );
}
