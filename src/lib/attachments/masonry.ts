import type { Attachment } from "svelte/attachments";
import { packDense, type PackItem } from "./masonryPack";

export type MasonryOptions = {
  rowHeight?: number;
  gap?: number;
};

type Tracked = {
  rowHeight: number;
  gap: number;
  span: number;
  x: number;
  y: number;
  columns: number;
  placed: boolean;
};

type Group = {
  container: HTMLElement;
  members: number;
  columnCount: number;
  trackPitch: number;
  width: number;
  height: number;
  heightTimer: ReturnType<typeof setTimeout> | null;
  countStale: boolean;
  packStale: boolean;
  mutations: MutationObserver;
  trackAnchor: HTMLElement;
};

const COLUMNS_ATTRIBUTE = "data-masonry-columns";
const HEIGHT_GROW_DELAY_MS = 250;

const tracked = new Map<HTMLElement, Tracked>();
const groups = new Map<HTMLElement, Group>();
const dirty = new Set<HTMLElement>();
let frame: number | null = null;
let observer: ResizeObserver | null = null;
let settleWaiters: Array<() => void> = [];

export function remeasureMasonry(): Promise<void> {
  return new Promise(resolve => {
    settleWaiters.push(resolve);
    for (const element of tracked.keys()) dirty.add(element);
    for (const group of groups.values()) group.countStale = true;
    scheduleFlush();
  });
}

export function flushMasonry() {
  if (frame !== null || dirty.size > 0) flush();
}

function scheduleFlush() {
  frame ??= requestAnimationFrame(flush);
}

function markDirty(element: HTMLElement) {
  dirty.add(element);
  scheduleFlush();
}

function readTracks(group: Group) {
  const style = getComputedStyle(group.container);
  const widths = style.gridTemplateColumns
    .split(/\s+/)
    .map(Number.parseFloat)
    .filter(width => Number.isFinite(width));
  const columnGap = Number.parseFloat(style.columnGap) || 0;
  group.countStale = false;
  group.packStale = true;
  group.columnCount = Math.max(widths.length, 1);
  group.trackPitch = (widths[0] ?? 0) + columnGap;
}

function columnsOf(element: HTMLElement, columnCount: number): number {
  const wanted = element.getAttribute(COLUMNS_ATTRIBUTE);
  if (wanted === null) return 1;
  if (wanted === "all") return columnCount;
  return Math.min(Math.max(Number.parseInt(wanted, 10) || 1, 1), columnCount);
}

function flush() {
  if (frame !== null) {
    cancelAnimationFrame(frame);
    frame = null;
  }

  for (const group of groups.values()) {
    if (group.countStale) readTracks(group);
  }

  for (const element of dirty) {
    const entry = tracked.get(element);
    if (!entry || (element.offsetHeight === 0 && entry.placed)) continue;
    const marginBottom =
      Number.parseFloat(getComputedStyle(element).marginBottom) || 0;
    const height = element.offsetHeight + marginBottom;
    const span = Math.max(
      1,
      Math.ceil((height + entry.gap) / (entry.rowHeight + entry.gap)),
    );
    if (span === entry.span && entry.placed) continue;
    entry.span = span;
    const group = groups.get(element.parentElement as HTMLElement);
    if (group) group.packStale = true;
  }
  dirty.clear();

  for (const group of groups.values()) {
    if (group.packStale) pack(group);
  }

  const waiters = settleWaiters;
  settleWaiters = [];
  for (const resolve of waiters) resolve();
}

function pack(group: Group) {
  group.packStale = false;
  const elements: HTMLElement[] = [];
  const items: PackItem[] = [];
  for (const child of group.container.children) {
    const element = child as HTMLElement;
    const entry = tracked.get(element);
    if (!entry) continue;
    elements.push(element);
    items.push({
      rows: entry.span,
      columns: columnsOf(element, group.columnCount),
    });
  }
  if (elements.length === 0) {
    writeHeight(group, 0);
    return;
  }

  const first = tracked.get(elements[0])!;
  const pitch = first.rowHeight + first.gap;
  const { placements, rows } = packDense(items, group.columnCount);

  const anchor = scrollAnchor(group, elements, pitch);
  elements.forEach((element, index) => {
    const entry = tracked.get(element)!;
    const { row, column } = placements[index];
    const columns = items[index].columns;
    const x = column * group.trackPitch;
    const y = row * pitch;
    if (!entry.placed || entry.x !== x || entry.y !== y) {
      element.style.translate = `${x}px ${y}px`;
      entry.x = x;
      entry.y = y;
    }
    if (!entry.placed || entry.columns !== columns) {
      element.style.gridColumn = `1 / ${1 + columns}`;
      entry.columns = columns;
    }
    entry.placed = true;
  });
  writeHeight(group, Math.max(0, rows * pitch - first.gap));

  if (anchor) {
    const shift = tracked.get(anchor.element)!.y - anchor.top;
    if (Math.abs(shift) > 0.5)
      window.scrollBy({ top: shift, behavior: "auto" });
  }
}

function writeHeight(group: Group, height: number) {
  if (group.heightTimer !== null) {
    clearTimeout(group.heightTimer);
    group.heightTimer = null;
  }
  if (group.height === 0 || height <= group.height) {
    applyHeight(group, height);
    return;
  }
  group.heightTimer = setTimeout(() => {
    group.heightTimer = null;
    applyHeight(group, height);
  }, HEIGHT_GROW_DELAY_MS);
}

function applyHeight(group: Group, height: number) {
  group.height = height;
  group.container.style.height = height === 0 ? "" : `${height}px`;
}

function scrollAnchor(
  group: Group,
  elements: HTMLElement[],
  pitch: number,
): { element: HTMLElement; top: number } | null {
  if (window.scrollY === 0) return null;
  const origin = group.container.getBoundingClientRect().top;
  let found: { element: HTMLElement; top: number } | null = null;
  for (const element of elements) {
    const entry = tracked.get(element)!;
    if (!entry.placed) continue;
    if (origin + entry.y + entry.span * pitch <= 0) continue;
    if (!found || entry.y < found.top) found = { element, top: entry.y };
  }
  return found;
}

function groupFor(container: HTMLElement): Group {
  const existing = groups.get(container);
  if (existing) return existing;
  if (getComputedStyle(container).position === "static") {
    container.style.position = "relative";
  }
  container.style.overflowAnchor = "none";
  const trackAnchor = document.createElement("div");
  trackAnchor.setAttribute("aria-hidden", "true");
  trackAnchor.style.cssText = "grid-column:1 / -1;height:0;pointer-events:none";
  container.append(trackAnchor);
  const group: Group = {
    trackAnchor,
    container,
    members: 0,
    columnCount: 1,
    trackPitch: 0,
    width: container.clientWidth,
    height: 0,
    heightTimer: null,
    countStale: true,
    packStale: true,
    mutations: new MutationObserver(records => {
      const relevant = records.some(
        record => record.target === container || record.type === "attributes",
      );
      if (!relevant) return;
      group.packStale = true;
      flush();
    }),
  };
  group.mutations.observe(container, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: [COLUMNS_ATTRIBUTE],
  });
  sharedObserver().observe(container);
  groups.set(container, group);
  return group;
}

function releaseGroup(group: Group) {
  group.mutations.disconnect();
  if (group.heightTimer !== null) clearTimeout(group.heightTimer);
  group.trackAnchor.remove();
  observer?.unobserve(group.container);
  group.container.style.height = "";
  groups.delete(group.container);
}

function sharedObserver() {
  observer ??= new ResizeObserver(records => {
    for (const record of records) {
      const target = record.target as HTMLElement;
      const group = groups.get(target);
      if (!group) dirty.add(target);
      else if (record.contentRect.width !== group.width) {
        group.width = record.contentRect.width;
        group.countStale = true;
      }
    }
    flush();
  });
  return observer;
}

export function masonry(options: MasonryOptions = {}): Attachment<HTMLElement> {
  const { rowHeight = 10, gap = 16 } = options;

  return element => {
    const container = element.parentElement;
    if (!container) return;
    const group = groupFor(container);
    group.members += 1;
    group.packStale = true;

    if (group.countStale) readTracks(group);
    const columns = columnsOf(element, group.columnCount);
    tracked.set(element, {
      rowHeight,
      gap,
      span: 1,
      x: 0,
      y: 0,
      columns,
      placed: false,
    });
    element.style.position = "absolute";
    element.style.left = "0";
    element.style.right = "0";
    element.style.top = "0";
    element.style.gridColumn = `1 / ${1 + columns}`;

    function onMediaSettled() {
      markDirty(element);
    }

    element.addEventListener("load", onMediaSettled, true);
    element.addEventListener("error", onMediaSettled, true);
    sharedObserver().observe(element);
    markDirty(element);

    return () => {
      element.removeEventListener("load", onMediaSettled, true);
      element.removeEventListener("error", onMediaSettled, true);
      observer?.unobserve(element);
      tracked.delete(element);
      dirty.delete(element);
      group.members -= 1;
      group.packStale = true;
      if (group.members === 0) releaseGroup(group);
    };
  };
}
