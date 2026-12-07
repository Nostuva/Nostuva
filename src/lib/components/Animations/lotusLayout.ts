import {
  EMBERS_PER_CRIMSON,
  LOTUSES_PER_EMBER,
  type LotusTier,
} from "../../utils/counterDays";

export interface NormalizedRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface PixelBox {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface PondArea {
  width: number;
  height: number;
  keepOut: NormalizedRect[];
}

export interface LotusSpot {
  x: number;
  y: number;
  scale: number;
  phases: number[];
  tier: LotusTier;
}

export interface PondLayout {
  bucket: number;
  crimson: LotusSpot[];
  ember: LotusSpot[];
  lotus: LotusSpot[];
}

const WATER_TOP = 0.12;
const WATER_BOTTOM = 0.93;
const SIDE_MARGIN = 0.03;
const SIDE_CLEARANCE = 1.9;
const PHASE_COUNT = 6;
const KEEP_OUT_STEPS = 32;
const SPACING_FACTOR = 1.9;
const SQUASH = 0.45;
const SHRINK_STEPS = [
  1, 0.9, 0.8, 0.71, 0.63, 0.56, 0.5, 0.45, 0.4, 0.35, 0.3, 0.25, 0.2,
];
const STRICT_ATTEMPTS_PER_STEP = 900;
const OPEN_WATER_CANDIDATES = 24;
const OPEN_WATER_REACH = 3;
const PAD_HALF_WIDTH = 1.75;
const FLOAT_REACH = 0.27;
const PETAL_HEIGHT = 1.12;
const PAD_DEPTH = 0.46;

export const PLANNED_EMBER = EMBERS_PER_CRIMSON - 1;
export const PLANNED_LOTUS = LOTUSES_PER_EMBER - 1;
export const PLANNED_CRIMSON = 9;
export const MAX_CRIMSON_FLOWERS = 24;
export const BUCKET_CRIMSON = [0, 2, 5, PLANNED_CRIMSON];
export const TIER_SIZE: Record<LotusTier, number> = { 1: 1, 2: 1.25, 3: 1.5 };

export function normalizeKeepOut(
  boxes: PixelBox[],
  width: number,
  height: number,
): NormalizedRect[] {
  return boxes.map(box => ({
    left: Math.floor((box.left / width) * KEEP_OUT_STEPS) / KEEP_OUT_STEPS,
    top: Math.floor((box.top / height) * KEEP_OUT_STEPS) / KEEP_OUT_STEPS,
    right: Math.ceil((box.right / width) * KEEP_OUT_STEPS) / KEEP_OUT_STEPS,
    bottom: Math.ceil((box.bottom / height) * KEEP_OUT_STEPS) / KEEP_OUT_STEPS,
  }));
}

export function hashString(text: string): number {
  let hash = 2166136261;
  for (let i = 0; i < text.length; i++) {
    hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
  }
  return hash >>> 0;
}

export function seededRandom(seed: number): () => number {
  let state = seed || 1;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function lotusBaseRadius(width: number, height: number): number {
  return Math.min(width, height * 0.5) * 0.1;
}

export function lotusScaleAt(y: number): number {
  const depth = Math.min(1, Math.max(0, (y - 0.15) / 0.78));
  return 0.55 + 0.45 * depth;
}

const PERSPECTIVE: Record<LotusTier, number> = { 1: 1, 2: 0.6, 3: 0.35 };

export function tierScaleAt(tier: LotusTier, y: number): number {
  return 1 - (1 - lotusScaleAt(y)) * PERSPECTIVE[tier];
}

function spotRadius(area: PondArea, spot: { scale: number }): number {
  return lotusBaseRadius(area.width, area.height) * spot.scale;
}

function touchesKeepOut(
  area: PondArea,
  x: number,
  y: number,
  radius: number,
): boolean {
  const reachX = (radius * (PAD_HALF_WIDTH + FLOAT_REACH)) / area.width;
  const reachUp = (radius * (PETAL_HEIGHT + FLOAT_REACH)) / area.height;
  const reachDown = (radius * (PAD_DEPTH + FLOAT_REACH)) / area.height;
  return area.keepOut.some(
    rect =>
      x + reachX > rect.left &&
      x - reachX < rect.right &&
      y + reachDown > rect.top &&
      y - reachUp < rect.bottom,
  );
}

function spacingRatio(
  area: PondArea,
  candidate: { x: number; y: number; scale: number },
  others: LotusSpot[],
): number {
  let tightest = Infinity;
  for (const other of others) {
    const dx = (candidate.x - other.x) * area.width;
    const dy = ((candidate.y - other.y) * area.height) / SQUASH;
    const required =
      (spotRadius(area, candidate) + spotRadius(area, other)) * SPACING_FACTOR;
    tightest = Math.min(tightest, Math.hypot(dx, dy) / required);
  }
  return tightest;
}

function openness(
  area: PondArea,
  candidate: { x: number; y: number; scale: number },
  placed: LotusSpot[],
): number {
  const radius = spotRadius(area, candidate);
  let nearest = OPEN_WATER_REACH;
  for (const rect of area.keepOut) {
    const gapX =
      Math.max(rect.left - candidate.x, 0, candidate.x - rect.right) *
      area.width;
    const gapY =
      Math.max(rect.top - candidate.y, 0, candidate.y - rect.bottom) *
      area.height;
    nearest = Math.min(nearest, Math.hypot(gapX, gapY / SQUASH) / radius);
  }
  const sideGap =
    (Math.min(candidate.x, 1 - candidate.x) * area.width) / radius;
  const crowding = placed.length
    ? spacingRatio(area, candidate, placed)
    : OPEN_WATER_REACH;
  return Math.min(nearest, sideGap, crowding);
}

function candidateAt(
  random: () => number,
  phases: number[],
  tier: LotusTier,
  area: PondArea,
  shrink: number,
): LotusSpot {
  const y = WATER_TOP + random() * (WATER_BOTTOM - WATER_TOP);
  const scale =
    tierScaleAt(tier, y) * (0.9 + 0.2 * random()) * TIER_SIZE[tier] * shrink;
  const radius = lotusBaseRadius(area.width, area.height) * scale;
  const margin = Math.max(SIDE_MARGIN, (radius * SIDE_CLEARANCE) / area.width);
  const x = margin + random() * (1 - 2 * margin);
  return { x, y, scale, phases, tier };
}

function phasesFor(seed: string): number[] {
  const random = seededRandom(hashString(`${seed}|phases`));
  return Array.from({ length: PHASE_COUNT }, () => random() * Math.PI * 2);
}

function placeInOpenWater(
  seed: string,
  step: number,
  tier: LotusTier,
  placed: LotusSpot[],
  area: PondArea,
): LotusSpot | null {
  const random = seededRandom(hashString(`${seed}|${step}`));
  const phases = phasesFor(seed);
  const shrink = SHRINK_STEPS[step];
  const wantsOpenWater = tier > 1;
  let best: LotusSpot | null = null;
  let bestOpenness = -Infinity;
  let found = 0;
  for (let attempt = 0; attempt < STRICT_ATTEMPTS_PER_STEP; attempt++) {
    const candidate = candidateAt(random, phases, tier, area, shrink);
    const radius = spotRadius(area, candidate);
    if (touchesKeepOut(area, candidate.x, candidate.y, radius)) continue;
    if (spacingRatio(area, candidate, placed) < 1) continue;
    if (!wantsOpenWater) return candidate;
    const score = openness(area, candidate, placed);
    if (score > bestOpenness) {
      bestOpenness = score;
      best = candidate;
    }
    found += 1;
    if (found >= OPEN_WATER_CANDIDATES) break;
  }
  return best;
}

export function pondBucket(crimson: number): number {
  if (crimson <= 0) return 0;
  if (crimson <= BUCKET_CRIMSON[1]) return 1;
  if (crimson <= BUCKET_CRIMSON[2]) return 2;
  return 3;
}

function planSlots(bucket: number): LotusTier[] {
  return [
    ...Array.from({ length: BUCKET_CRIMSON[bucket] }, () => 3 as const),
    ...Array.from({ length: PLANNED_EMBER }, () => 2 as const),
    ...Array.from({ length: PLANNED_LOTUS }, () => 1 as const),
  ];
}

function tryShrink(
  seedBase: string,
  slots: LotusTier[],
  step: number,
  area: PondArea,
): LotusSpot[] | null {
  const placed: LotusSpot[] = [];
  const counters: Record<LotusTier, number> = { 1: 0, 2: 0, 3: 0 };
  for (const tier of slots) {
    const index = counters[tier]++;
    const spot = placeInOpenWater(
      `${seedBase}|${tier}|${index}`,
      step,
      tier,
      placed,
      area,
    );
    if (!spot) return null;
    placed.push(spot);
  }
  return placed;
}

function hiddenSpot(phases: number[], tier: LotusTier): LotusSpot {
  return { x: 0.5, y: WATER_TOP, scale: 0, phases, tier };
}

function placeShrunk(
  seed: string,
  tier: LotusTier,
  placed: LotusSpot[],
  area: PondArea,
): LotusSpot {
  for (let step = 0; step < SHRINK_STEPS.length; step++) {
    const spot = placeInOpenWater(seed, step, tier, placed, area);
    if (spot) return spot;
  }
  return hiddenSpot(phasesFor(seed), tier);
}

function crowdedPlan(
  seedBase: string,
  slots: LotusTier[],
  area: PondArea,
): LotusSpot[] {
  const placed: LotusSpot[] = [];
  const counters: Record<LotusTier, number> = { 1: 0, 2: 0, 3: 0 };
  for (const tier of slots) {
    const index = counters[tier]++;
    placed.push(
      placeShrunk(`${seedBase}|${tier}|${index}`, tier, placed, area),
    );
  }
  return placed;
}

function splitByTier(slots: LotusTier[], spots: LotusSpot[]): PondLayout {
  const layout: PondLayout = { bucket: 0, crimson: [], ember: [], lotus: [] };
  slots.forEach((tier, position) => {
    const list =
      tier === 3 ? layout.crimson : tier === 2 ? layout.ember : layout.lotus;
    list.push(spots[position]);
  });
  return layout;
}

export function spotOf(
  layout: PondLayout,
  tier: LotusTier,
  index: number,
): LotusSpot | undefined {
  const list =
    tier === 3 ? layout.crimson : tier === 2 ? layout.ember : layout.lotus;
  return list[index];
}

export function placePond(
  memoryId: string,
  day: string,
  crimson: number,
  area: PondArea,
  existing: PondLayout | null = null,
): PondLayout {
  const bucket = pondBucket(crimson);
  const seedBase = `${memoryId}|${day}|${bucket}`;
  let layout = existing && existing.bucket === bucket ? existing : null;
  if (!layout) {
    const slots = planSlots(bucket);
    let spots: LotusSpot[] | null = null;
    for (let step = 0; step < SHRINK_STEPS.length && !spots; step++) {
      spots = tryShrink(seedBase, slots, step, area);
    }
    layout = splitByTier(slots, spots ?? crowdedPlan(seedBase, slots, area));
    layout.bucket = bucket;
  }
  if (layout.crimson.length < crimson) {
    const crimsonSpots = layout.crimson.slice();
    const placed = [...crimsonSpots, ...layout.ember, ...layout.lotus];
    for (let index = crimsonSpots.length; index < crimson; index++) {
      const spot = placeShrunk(`${seedBase}|3|${index}`, 3, placed, area);
      crimsonSpots.push(spot);
      placed.push(spot);
    }
    layout = { ...layout, crimson: crimsonSpots };
  }
  return layout;
}

export function flowerCount(layout: PondLayout): number {
  return layout.crimson.length + layout.ember.length + layout.lotus.length;
}
