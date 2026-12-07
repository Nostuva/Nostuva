import { SvelteMap } from "svelte/reactivity";
import { peekFieldThumbnail } from "$lib/components/Field/thumbnails";
import { extractDominantColors } from "$lib/utils/extractDominantColors";
import type { Memory } from "$types";

export type Subject = readonly [number, number, number, number];

export interface Visual {
  colors: string[];
  subject: Subject | null;
}

const SWATCHES = 3;
const GRID = 24;
const MIN_SPAN = 0.22;

const cache = new SvelteMap<string, Visual>();
const retrying = new Set<string>();
const measuring = new Set<string>();

export function visualOf(id: string): Visual | undefined {
  return cache.get(id);
}

function loadImage(url: string): Promise<HTMLImageElement | null> {
  return new Promise(resolve => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = url;
  });
}

function distance(a: readonly number[], b: readonly number[]) {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

export function estimateSubject(data: Uint8ClampedArray): Subject | null {
  const cell = (x: number, y: number) => {
    const at = (y * GRID + x) * 4;
    return [data[at], data[at + 1], data[at + 2]];
  };
  const border: number[][] = [];
  for (let i = 0; i < GRID; i++) {
    border.push(cell(i, 0), cell(i, GRID - 1), cell(0, i), cell(GRID - 1, i));
  }
  const ground = [0, 1, 2].map(channel => {
    const sorted = border.map(px => px[channel]).sort((a, b) => a - b);
    return sorted[Math.floor(sorted.length / 2)];
  });
  const scores: number[] = [];
  for (let y = 0; y < GRID; y++) {
    for (let x = 0; x < GRID; x++) scores.push(distance(cell(x, y), ground));
  }
  const peak = Math.max(...scores);
  if (peak < 40) return null;
  const cut = peak * 0.45;
  let left = GRID;
  let right = -1;
  let top = GRID;
  let bottom = -1;
  const columns = new Array<number>(GRID).fill(0);
  const rows = new Array<number>(GRID).fill(0);
  scores.forEach((score, at) => {
    if (score < cut) return;
    columns[at % GRID] += 1;
    rows[Math.floor(at / GRID)] += 1;
  });
  columns.forEach((count, x) => {
    if (count < 2) return;
    left = Math.min(left, x);
    right = Math.max(right, x);
  });
  rows.forEach((count, y) => {
    if (count < 2) return;
    top = Math.min(top, y);
    bottom = Math.max(bottom, y);
  });
  if (right < left || bottom < top) return null;
  const box: [number, number, number, number] = [
    left / GRID,
    top / GRID,
    (right - left + 1) / GRID,
    (bottom - top + 1) / GRID,
  ];
  if (box[2] < MIN_SPAN || box[3] < MIN_SPAN) return null;
  if (box[2] > 0.94 && box[3] > 0.94) return null;
  return box;
}

async function measure(memory: Memory, url: string): Promise<Visual | null> {
  const image = await loadImage(url);
  if (!image) return null;
  const canvas = document.createElement("canvas");
  canvas.width = GRID;
  canvas.height = GRID;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;
  context.drawImage(image, 0, 0, GRID, GRID);
  const stored = memory.colors?.slice(0, SWATCHES).map(color => color.hex);
  const colors = stored?.length
    ? stored
    : extractDominantColors(image, SWATCHES).map(color => color.hex);
  return {
    colors,
    subject: estimateSubject(context.getImageData(0, 0, GRID, GRID).data),
  };
}

export function ensureVisual(memory: Memory, attempts = 12) {
  if (
    cache.has(memory.id) ||
    retrying.has(memory.id) ||
    measuring.has(memory.id)
  )
    return;
  const file = memory.attachments?.[0];
  if (memory.type !== "image" || !file) return;
  const url = peekFieldThumbnail(file.id);
  if (!url) {
    if (attempts <= 0) return;
    retrying.add(memory.id);
    setTimeout(() => {
      retrying.delete(memory.id);
      ensureVisual(memory, attempts - 1);
    }, 350);
    return;
  }
  measuring.add(memory.id);
  void measure(memory, url).then(visual => {
    measuring.delete(memory.id);
    if (visual) cache.set(memory.id, visual);
  });
}
