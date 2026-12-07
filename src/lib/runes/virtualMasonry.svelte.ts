import { untrack } from "svelte";
import type { Attachment } from "svelte/attachments";
import { DensePacker } from "$lib/attachments/masonryPack";
import { readColumnTracks } from "$lib/utils/memoryLayout";
import type { TileRect } from "./gridFocus";

export type VirtualEntry = {
  id: string;
  /** Changes whenever the card may render differently. */
  version: string;
  kind: string;
  /** Width over height of the card's picture, when it has one. */
  aspect?: number | null;
};

export type PlacedTile = {
  id: string;
  index: number;
  x: number;
  y: number;
  columns: number;
};

type Extra = { element: HTMLElement; height: number; margin: number };

type Stat = { sum: number; count: number };

const COLUMNS_ATTRIBUTE = "data-masonry-columns";
const ID_ATTRIBUTE = "data-virtual-id";
const OVERSCAN_ABOVE = 0.6;
const OVERSCAN_BELOW = 1.4;
const PREFETCH_BELOW = 3;
const DEAD_GAP_PX = 48;
const DEFAULT_HEIGHT = 196;
const TILE_MARGIN_FALLBACK = 8;
/** A page scrollbar appearing narrows columns by a pixel or two. */
const NEAR_WIDTHS = [0, -1, 1, -2, 2, -3, 3, -4, 4];

const measuredHeights = new Map<
  number,
  Map<string, { version: string; height: number }>
>();
const kindStats = new Map<string, Stat>();
const pictureOffsets = new Map<string, Stat>();
const owners = new WeakMap<HTMLElement, VirtualMasonry>();

/** The virtual grid that owns this grid element, if any. */
export function virtualMasonryFor(element: HTMLElement | null | undefined) {
  return element ? owners.get(element) : undefined;
}

function learn(stats: Map<string, Stat>, key: string, value: number) {
  const stat = stats.get(key) ?? { sum: 0, count: 0 };
  if (stat.count >= 200) {
    stat.sum -= stat.sum / stat.count;
    stat.count -= 1;
  }
  stat.sum += value;
  stat.count += 1;
  stats.set(key, stat);
}

function mean(stats: Map<string, Stat>, key: string): number | undefined {
  const stat = stats.get(key);
  return stat && stat.count > 0 ? stat.sum / stat.count : undefined;
}

function heightsFor(width: number) {
  let heights = measuredHeights.get(width);
  if (!heights) {
    heights = new Map();
    measuredHeights.set(width, heights);
  }
  return heights;
}

function columnsOf(element: HTMLElement, columnCount: number): number {
  const wanted = element.getAttribute(COLUMNS_ATTRIBUTE);
  if (wanted === null) return 1;
  if (wanted === "all") return columnCount;
  return Math.min(Math.max(Number.parseInt(wanted, 10) || 1, 1), columnCount);
}

function sameTiles(a: PlacedTile[], b: PlacedTile[]): boolean {
  if (a.length !== b.length) return false;
  for (let index = 0; index < a.length; index += 1) {
    const left = a[index];
    const right = b[index];
    if (
      left.id !== right.id ||
      left.x !== right.x ||
      left.y !== right.y ||
      left.index !== right.index ||
      left.columns !== right.columns
    ) {
      return false;
    }
  }
  return true;
}

/**
 * A masonry grid that packs every entry but mounts only the tiles near the
 * viewport. Heights come from measurements kept for the session, or from
 * estimates learned per card kind until the card has been measured once.
 */
export class VirtualMasonry {
  visible = $state.raw<PlacedTile[]>([]);
  /** Ids worth having content for: the mounted tiles plus the next screens. */
  upcoming = $state.raw<string[]>([]);
  ready = $state(false);

  #entries: VirtualEntry[] = [];
  #indexOf = new Map<string, number>();
  #extras: Extra[] = [];
  #packer = new DensePacker();
  #root: HTMLElement | null = null;
  #rootTop = 0;
  #columnCount = 1;
  #columnWidth = 0;
  #trackPitch = 0;
  #tileMargin: number | null = null;
  #frame: number | null = null;
  #tracksStale = true;
  #observer: ResizeObserver | null = null;
  #pendingChange = Number.POSITIVE_INFINITY;
  #remaining = { packed: -1, revision: -1, sum: 0 };
  #revision = 0;

  #initialScroll: ((grid: VirtualMasonry) => number | null) | null;

  /**
   * `initialScroll` may return the document scroll offset the grid should open
   * at (a restored position), so its first frame already mounts those tiles.
   */
  constructor(
    entries: () => VirtualEntry[],
    initialScroll: ((grid: VirtualMasonry) => number | null) | null = null,
  ) {
    this.#initialScroll = initialScroll;
    $effect.pre(() => {
      const next = entries();
      untrack(() => this.#setEntries(next));
    });
  }

  get columnWidth(): number {
    return this.#columnWidth;
  }

  observe: Attachment<HTMLElement> = root => {
    this.#root = root;
    owners.set(root, this);
    root.style.overflowAnchor = "none";
    const resize = new ResizeObserver(() => {
      this.#tracksStale = true;
      this.#schedule();
    });
    resize.observe(root);
    const onScroll = () => this.#schedule();
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll, { passive: true });
    // Untracked: this attachment must not re-run (and drop its observers)
    // whenever the state the first updates read changes.
    untrack(() => {
      this.#update();
      // The first pass gave the grid its height, which can add the page
      // scrollbar and narrow the columns; read them again before placing tiles.
      this.#tracksStale = true;
      this.#update();
      const initial = this.#initialScroll?.(this);
      this.#initialScroll = null;
      if (initial !== null && initial !== undefined) {
        window.scrollTo({ top: Math.max(0, initial), behavior: "auto" });
        this.#update();
      }
    });
    return () => {
      resize.disconnect();
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
      this.#observer?.disconnect();
      this.#observer = null;
      if (this.#frame !== null) cancelAnimationFrame(this.#frame);
      this.#frame = null;
      owners.delete(root);
      root.style.height = "";
      this.#root = null;
      this.ready = false;
    };
  };

  /** Places a non-memory element (composer, empty state) before the tiles. */
  extra: Attachment<HTMLElement> = element => {
    const extra: Extra = {
      element,
      height: 0,
      margin: Number.parseFloat(getComputedStyle(element).marginBottom) || 0,
    };
    this.#extras.push(extra);
    this.#sortExtras();
    element.style.position = "absolute";
    element.style.left = "0";
    element.style.right = "0";
    element.style.top = "0";
    this.#sizes().observe(element);
    this.#invalidate(0);
    return () => {
      this.#observer?.unobserve(element);
      this.#extras = this.#extras.filter(candidate => candidate !== extra);
      for (const property of [
        "position",
        "left",
        "right",
        "top",
        "translate",
        "grid-column",
      ]) {
        element.style.removeProperty(property);
      }
      this.#invalidate(0);
    };
  };

  measure(id: string): Attachment<HTMLElement> {
    return element => {
      element.setAttribute(ID_ATTRIBUTE, id);
      this.#sizes().observe(element);
      return () => this.#observer?.unobserve(element);
    };
  }

  /** Positions of every packed tile, in viewport coordinates. */
  tileRects(): TileRect[] {
    this.#packThrough(Number.POSITIVE_INFINITY);
    const origin = this.#root?.getBoundingClientRect().top ?? 0;
    const rects: TileRect[] = [];
    const offset = this.#extras.length;
    for (let index = 0; index < this.#entries.length; index += 1) {
      const placement = this.#packer.placement(index + offset);
      const item = this.#packer.item(index + offset);
      if (!placement || !item) continue;
      rects.push({
        id: this.#entries[index].id,
        left: placement.column * this.#trackPitch,
        top: origin + placement.row,
        width: item.columns * this.#trackPitch,
        height: item.rows,
      });
    }
    return rects;
  }

  /** Document scroll offset that brings the entry's top into view. */
  topOf(id: string): number | null {
    const index = this.#indexOf.get(id);
    if (index === undefined) return null;
    this.#packThrough(index + this.#extras.length);
    const placement = this.#packer.placement(index + this.#extras.length);
    return placement ? this.#rootTop + placement.row : null;
  }

  #setEntries(next: VirtualEntry[]) {
    const previous = this.#entries;
    let first = 0;
    const shared = Math.min(previous.length, next.length);
    while (
      first < shared &&
      previous[first].id === next[first].id &&
      previous[first].version === next[first].version
    ) {
      first += 1;
    }
    this.#entries = next;
    this.#revision += 1;
    this.#indexOf = new Map(next.map((entry, index) => [entry.id, index]));
    if (first === previous.length && first === next.length) return;
    this.#invalidate(first + this.#extras.length);
  }

  #sortExtras() {
    this.#extras.sort((a, b) =>
      a.element.compareDocumentPosition(b.element) &
      Node.DOCUMENT_POSITION_FOLLOWING
        ? -1
        : 1,
    );
  }

  #sizes(): ResizeObserver {
    this.#observer ??= new ResizeObserver(records => {
      for (const record of records) this.#record(record);
      this.#schedule();
    });
    return this.#observer;
  }

  #record(record: ResizeObserverEntry) {
    const element = record.target as HTMLElement;
    const box = record.borderBoxSize?.[0]?.blockSize ?? element.offsetHeight;
    const extra = this.#extras.findIndex(
      candidate => candidate.element === element,
    );
    if (extra >= 0) {
      const height = Math.ceil(box + this.#extras[extra].margin);
      if (height !== this.#extras[extra].height) {
        this.#extras[extra].height = height;
        this.#invalidate(extra);
      }
      return;
    }
    const id = element.getAttribute(ID_ATTRIBUTE);
    const index = id === null ? undefined : this.#indexOf.get(id);
    if (id === null || index === undefined || box === 0) return;
    this.#tileMargin ??=
      Number.parseFloat(getComputedStyle(element).marginBottom) ||
      TILE_MARGIN_FALLBACK;
    const height = Math.ceil(box + this.#tileMargin);
    const entry = this.#entries[index];
    const width = Math.round(
      record.borderBoxSize?.[0]?.inlineSize ?? element.offsetWidth,
    );
    // A tile resizes when the columns change, while the grid itself may not.
    if (width !== Math.round(this.#columnWidth)) this.#tracksStale = true;
    const known = heightsFor(width).get(id);
    if (known?.version === entry.version && known.height === height) return;
    heightsFor(width).set(id, { version: entry.version, height });
    learn(kindStats, `${width}|${entry.kind}`, height);
    if (entry.aspect && entry.aspect > 0) {
      learn(
        pictureOffsets,
        `${width}|${entry.kind}`,
        height - width / entry.aspect,
      );
    }
    const packed = this.#packer.item(index + this.#extras.length);
    if (!packed || packed.rows !== height) {
      this.#invalidate(index + this.#extras.length);
    }
  }

  #estimate(entry: VirtualEntry): number {
    const width = Math.round(this.#columnWidth);
    const known = this.#knownHeight(entry, width);
    if (known !== undefined) return known;
    const key = `${width}|${entry.kind}`;
    if (entry.aspect && entry.aspect > 0) {
      const offset = mean(pictureOffsets, key);
      if (offset !== undefined)
        return Math.round(width / entry.aspect + offset);
    }
    return Math.round(mean(kindStats, key) ?? DEFAULT_HEIGHT);
  }

  /** A measurement at this width, or else at the nearest width a few px away. */
  #knownHeight(entry: VirtualEntry, width: number): number | undefined {
    for (const delta of NEAR_WIDTHS) {
      const known = measuredHeights.get(width + delta)?.get(entry.id);
      if (known?.version === entry.version) return known.height;
    }
    return undefined;
  }

  #invalidate(packIndex: number) {
    this.#pendingChange = Math.min(this.#pendingChange, packIndex);
    this.#schedule();
  }

  #schedule() {
    if (this.#frame !== null || !this.#root) return;
    this.#frame = requestAnimationFrame(() => {
      this.#frame = null;
      this.#update();
    });
  }

  #readTracks(root: HTMLElement): boolean {
    const style = getComputedStyle(root);
    const tracks = readColumnTracks(style.gridTemplateColumns);
    const columnGap = Number.parseFloat(style.columnGap) || 0;
    const columnCount = Math.max(tracks.columns, 1);
    const changed =
      columnCount !== this.#columnCount ||
      Math.round(tracks.width) !== Math.round(this.#columnWidth);
    this.#columnCount = columnCount;
    this.#columnWidth = tracks.width;
    this.#trackPitch = tracks.width + columnGap;
    this.#tracksStale = false;
    return changed;
  }

  #packThrough(limit: number) {
    if (this.#pendingChange !== Number.POSITIVE_INFINITY) {
      this.#packer.invalidateFrom(this.#pendingChange);
      this.#pendingChange = Number.POSITIVE_INFINITY;
    }
    const offset = this.#extras.length;
    const total = offset + this.#entries.length;
    const last = Math.min(limit, total - 1);
    for (let index = this.#packer.packedCount; index <= last; index += 1) {
      if (index < offset) {
        const extra = this.#extras[index];
        this.#packer.push({
          rows: Math.max(1, extra.height),
          columns: columnsOf(extra.element, this.#columnCount),
        });
      } else {
        this.#packer.push({
          rows: this.#estimate(this.#entries[index - offset]),
          columns: 1,
        });
      }
    }
  }

  /** Packs until no later tile can land above `bottom`. */
  #packCovering(bottom: number) {
    const offset = this.#extras.length;
    const total = offset + this.#entries.length;
    this.#packThrough(offset - 1);
    while (this.#packer.packedCount < total) {
      if (
        this.#packer.packedCount >= offset &&
        this.#packer.frontier(DEAD_GAP_PX) > bottom
      ) {
        return;
      }
      this.#packThrough(this.#packer.packedCount + 31);
    }
  }

  #anchor(viewTop: number): { index: number; row: number } | null {
    if (window.scrollY <= 0) return null;
    let best: { index: number; row: number } | null = null;
    for (const tile of this.visible) {
      const packIndex = tile.index + this.#extras.length;
      const item = this.#packer.item(packIndex);
      if (!item || tile.y + item.rows <= viewTop) continue;
      if (!best || tile.y < best.row) best = { index: packIndex, row: tile.y };
    }
    return best;
  }

  /** Estimated rows still needed for the entries not packed yet. */
  #remainingRows(from: number): number {
    const cached = this.#remaining;
    if (cached.packed !== from || cached.revision !== this.#revision) {
      let sum = 0;
      for (
        let index = Math.max(0, from);
        index < this.#entries.length;
        index += 1
      ) {
        sum += this.#estimate(this.#entries[index]);
      }
      this.#remaining = { packed: from, revision: this.#revision, sum };
    }
    return this.#remaining.sum / this.#columnCount;
  }

  #update() {
    const root = this.#root;
    if (!root) return;
    if (this.#tracksStale && this.#readTracks(root)) {
      this.#packer.reset(this.#columnCount);
      this.#pendingChange = Number.POSITIVE_INFINITY;
      this.#revision += 1;
    }
    if (this.#columnWidth <= 0) return;

    this.#rootTop = root.getBoundingClientRect().top + window.scrollY;
    const viewTop = window.scrollY - this.#rootTop;
    const anchor =
      this.#pendingChange !== Number.POSITIVE_INFINITY
        ? this.#anchor(viewTop)
        : null;

    const viewport = window.innerHeight;
    const top = viewTop - viewport * OVERSCAN_ABOVE;
    const bottom = viewTop + viewport * (1 + OVERSCAN_BELOW);
    const prefetchBottom = viewTop + viewport * (1 + PREFETCH_BELOW);
    this.#packCovering(prefetchBottom);

    if (anchor && anchor.index < this.#packer.packedCount) {
      const shift = this.#packer.placement(anchor.index)!.row - anchor.row;
      if (Math.abs(shift) >= 1)
        window.scrollBy({ top: shift, behavior: "auto" });
    }

    const offset = this.#extras.length;
    for (let index = 0; index < offset; index += 1) {
      const placement = this.#packer.placement(index);
      const item = this.#packer.item(index);
      if (!placement || !item) continue;
      const element = this.#extras[index].element;
      element.style.translate = `${placement.column * this.#trackPitch}px ${placement.row}px`;
      element.style.gridColumn = `1 / ${1 + item.columns}`;
    }

    const tiles: PlacedTile[] = [];
    const upcoming: string[] = [];
    const packed = this.#packer.packedCount;
    for (let index = offset; index < packed; index += 1) {
      const placement = this.#packer.placement(index)!;
      const item = this.#packer.item(index)!;
      const entry = this.#entries[index - offset];
      if (placement.row + item.rows < top || placement.row > prefetchBottom)
        continue;
      upcoming.push(entry.id);
      if (placement.row > bottom) continue;
      tiles.push({
        id: entry.id,
        index: index - offset,
        x: placement.column * this.#trackPitch,
        y: placement.row,
        columns: item.columns,
      });
    }

    const rows = this.#packer.rows + this.#remainingRows(packed - offset);
    const height = Math.max(0, Math.round(rows));
    const wanted = height === 0 ? "" : `${height}px`;
    if (root.style.height !== wanted) root.style.height = wanted;

    if (!sameTiles(tiles, this.visible)) this.visible = tiles;
    if (
      upcoming.length !== this.upcoming.length ||
      upcoming.some((id, index) => id !== this.upcoming[index])
    ) {
      this.upcoming = upcoming;
    }
    this.ready = true;
  }
}
