export type PackItem = { rows: number; columns: number };

export type Placement = { row: number; column: number };

type Gap = { start: number; end: number };

export function packDense(
  items: readonly PackItem[],
  columnCount: number,
): { placements: Placement[]; rows: number } {
  const count = Math.max(1, columnCount);
  const free: Gap[][] = Array.from({ length: count }, () => [
    { start: 0, end: Infinity },
  ]);
  const placements: Placement[] = [];
  let rows = 0;

  for (const item of items) {
    const height = Math.max(1, item.rows);
    const span = Math.min(Math.max(1, item.columns), count);
    const placement =
      span === 1 ? findSingle(free, height) : findWide(free, height, span);
    for (
      let column = placement.column;
      column < placement.column + span;
      column += 1
    ) {
      carve(free[column], placement.row, height);
    }
    placements.push(placement);
    rows = Math.max(rows, placement.row + height);
  }

  return { placements, rows };
}

function findSingle(free: Gap[][], height: number): Placement {
  let best: Placement = { row: Infinity, column: 0 };
  for (let column = 0; column < free.length; column += 1) {
    const gap = free[column].find(
      candidate => candidate.end - candidate.start >= height,
    );
    if (gap && gap.start < best.row) best = { row: gap.start, column };
  }
  return best;
}

function findWide(free: Gap[][], height: number, span: number): Placement {
  let best: Placement = { row: Infinity, column: 0 };
  for (let column = 0; column + span <= free.length; column += 1) {
    const window = free.slice(column, column + span);
    const starts = window
      .flatMap(gaps => gaps.map(gap => gap.start))
      .sort((a, b) => a - b);
    const row = starts.find(start =>
      window.every(gaps =>
        gaps.some(gap => gap.start <= start && gap.end >= start + height),
      ),
    );
    if (row !== undefined && row < best.row) best = { row, column };
  }
  return best;
}

function carve(gaps: Gap[], row: number, height: number) {
  const index = gaps.findIndex(
    gap => gap.start <= row && gap.end >= row + height,
  );
  const gap = gaps[index];
  const before = row > gap.start ? [{ start: gap.start, end: row }] : [];
  const after =
    row + height < gap.end ? [{ start: row + height, end: gap.end }] : [];
  gaps.splice(index, 1, ...before, ...after);
}

const CHECKPOINT_EVERY = 64;

type Checkpoint = { free: Gap[][]; rows: number };

function copyFree(free: Gap[][]): Gap[][] {
  return free.map(gaps => gaps.map(gap => ({ ...gap })));
}

/**
 * The same greedy dense packing as `packDense`, kept incrementally: placing
 * item i never moves an earlier item, so a changed item only repacks from the
 * checkpoint before it.
 */
export class DensePacker {
  #columnCount = 1;
  #items: PackItem[] = [];
  #placements: Placement[] = [];
  #checkpoints: Checkpoint[] = [];
  #free: Gap[][] = [[{ start: 0, end: Infinity }]];
  #rows = 0;

  get columnCount(): number {
    return this.#columnCount;
  }

  get packedCount(): number {
    return this.#placements.length;
  }

  get rows(): number {
    return this.#rows;
  }

  placement(index: number): Placement | undefined {
    return this.#placements[index];
  }

  item(index: number): PackItem | undefined {
    return this.#items[index];
  }

  /** The highest row a later item of at least `minRows` could still take. */
  frontier(minRows: number): number {
    let lowest = Number.POSITIVE_INFINITY;
    for (const gaps of this.#free) {
      for (const gap of gaps) {
        if (gap.end - gap.start >= minRows && gap.start < lowest) {
          lowest = gap.start;
        }
      }
    }
    return lowest;
  }

  reset(columnCount: number) {
    this.#columnCount = Math.max(1, columnCount);
    this.#items = [];
    this.#placements = [];
    this.#checkpoints = [];
    this.#free = Array.from({ length: this.#columnCount }, () => [
      { start: 0, end: Infinity },
    ]);
    this.#rows = 0;
  }

  /** Forgets placements from `index` on, so they are packed again. */
  invalidateFrom(index: number) {
    if (index >= this.#placements.length) {
      this.#items.length = Math.min(this.#items.length, index);
      return;
    }
    const checkpointIndex = Math.floor(index / CHECKPOINT_EVERY);
    const checkpoint = this.#checkpoints[checkpointIndex];
    const keep = checkpointIndex * CHECKPOINT_EVERY;
    this.#checkpoints.length = checkpointIndex;
    this.#placements.length = keep;
    this.#items.length = keep;
    if (checkpoint) {
      this.#free = copyFree(checkpoint.free);
      this.#rows = checkpoint.rows;
    } else {
      this.reset(this.#columnCount);
    }
  }

  push(item: PackItem): Placement {
    const index = this.#placements.length;
    if (index % CHECKPOINT_EVERY === 0) {
      this.#checkpoints[index / CHECKPOINT_EVERY] = {
        free: copyFree(this.#free),
        rows: this.#rows,
      };
    }
    const height = Math.max(1, item.rows);
    const span = Math.min(Math.max(1, item.columns), this.#columnCount);
    const placement =
      span === 1
        ? findSingle(this.#free, height)
        : findWide(this.#free, height, span);
    for (
      let column = placement.column;
      column < placement.column + span;
      column += 1
    ) {
      carve(this.#free[column], placement.row, height);
    }
    this.#items.push({ rows: height, columns: span });
    this.#placements.push(placement);
    this.#rows = Math.max(this.#rows, placement.row + height);
    return placement;
  }
}

export function parseColumnSpan(
  start: string,
  end: string,
  columnCount: number,
): number {
  const spanOf = (value: string) => {
    const match = /^span\s+(\d+)$/.exec(value.trim());
    return match ? Number(match[1]) : null;
  };
  const fromStart = spanOf(start);
  if (fromStart !== null) return Math.min(fromStart, columnCount);
  const fromEnd = spanOf(end);
  if (fromEnd !== null) return Math.min(fromEnd, columnCount);
  if (start.trim() === "1" && end.trim() === "-1") return columnCount;
  return 1;
}
