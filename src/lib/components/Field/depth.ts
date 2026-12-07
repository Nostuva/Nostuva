import type { Ctx, FieldItem, Pose, PoseFn, Rect } from "./types";

export const NEAR = 0.8;
export const FAR = 17;
export const CYCLE = FAR - NEAR;
export const REFERENCE_DEPTH = 6;
export const TRAVEL_SPEED = 0.42;
export const SURGE_SPEED = 7;
export const STILL_TRAVEL = 0;

const FOG = 0.095;
const GAIN = 1;
const FAR_GAIN = 0.34;
const FOCUS_LIFT = 0.45;
const NEAR_SOFT = 1.4;
const FOCUS_NEAR = 6.4;
const FOCUS_FAR = 11.5;
const CARD_UNITS = 1.15;
const CARD_PIXELS = 150;
const FAR_MIN_DEPTH = 5;
const CLEAR_FEATHER = 150;
const CLEAR_FLOOR = 0.1;
const SURGE_LIFT = 0.55;
const POINTER_REACH = 0.32;
const R2_A = 0.7548776662466927;
const R2_B = 0.5698402909980532;
const GOLDEN = 0.6180339887498949;
const RING_MIN = 0.25;
const RING_MAX = 1.75;

export const clamp = (v: number, lo = 0, hi = 1) =>
  Math.min(hi, Math.max(lo, v));

export function smoothstep(edge0: number, edge1: number, v: number) {
  const t = clamp((v - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

function smootherstep(v: number) {
  const x = clamp(v);
  return x * x * x * (x * (x * 6 - 15) + 10);
}

function hash(n: number) {
  let h = (n | 0) + 0x6d2b79f5;
  h = Math.imul(h ^ (h >>> 15), h | 1);
  h ^= h + Math.imul(h ^ (h >>> 7), h | 61);
  return ((h ^ (h >>> 14)) >>> 0) / 4294967296;
}

export function pathPoint(z: number) {
  return {
    x: 2.4 * Math.sin(0.052 * z + 0.5) + 1.0 * Math.sin(0.137 * z + 2.1),
    y: 1.3 * Math.sin(0.041 * z + 1.2) + 0.55 * Math.sin(0.113 * z + 0.3),
  };
}

export function focalFor(rect: Rect) {
  const scale = clamp(Math.sqrt(rect.w * rect.h) / 1100, 0.55, 1.7);
  return (450 * scale) / Math.tan((52 * Math.PI) / 360);
}

export interface DepthSlot {
  ring: number;
  theta: number;
  orbit: number;
  size: number;
  offset: number;
  roll: number;
  yaw: number;
  pitch: number;
  wobble: number;
  amp: readonly [number, number, number];
  rate: readonly [number, number, number];
  phase: readonly [number, number, number];
}

export function depthSlot(order: number): DepthSlot {
  const h = (n: number) => hash(order * 17 + n);
  const radial = (order * R2_A + 0.31) % 1;
  return {
    ring: Math.sqrt(
      RING_MIN * RING_MIN +
        (RING_MAX * RING_MAX - RING_MIN * RING_MIN) * radial,
    ),
    theta: ((order * R2_B + 0.17) % 1) * Math.PI * 2,
    orbit: (h(3) < 0.5 ? -1 : 1) * (0.006 + h(4) * 0.014),
    size: 0.86 + h(2) * 0.5,
    offset: ((order * GOLDEN + 0.07) % 1) * CYCLE,
    roll: (h(7) - 0.5) * 0.3,
    yaw: (h(5) - 0.5) * 28,
    pitch: (h(6) - 0.5) * 17,
    wobble: 0.05 + h(8) * 0.1,
    amp: [0.25 + h(9) * 0.45, 0.2 + h(10) * 0.4, 0.2 + h(11) * 0.4],
    rate: [0.05 + h(12) * 0.08, 0.04 + h(13) * 0.08, 0.05 + h(14) * 0.07],
    phase: [h(15) * 6.283, h(16) * 6.283, h(17) * 6.283],
  };
}

export function depthAt(slot: DepthSlot, travel: number, far: boolean) {
  const run = slot.offset + travel;
  const lap = Math.floor(run / CYCLE);
  const fraction = (run - lap * CYCLE) / CYCLE;
  const nearest = far ? FAR_MIN_DEPTH : NEAR;
  return { depth: FAR - fraction * (FAR - nearest), lap };
}

function nearSoftness(depth: number) {
  return 1 - smootherstep((depth - NEAR_SOFT) / (FOCUS_NEAR - NEAR_SOFT));
}

function farSoftness(depth: number) {
  return smootherstep((depth - FOCUS_FAR) / (FAR - FOCUS_FAR));
}

export function depthOpacity(depth: number, far = false) {
  const fog = Math.exp(-FOG * Math.max(depth - 1.5, 0));
  const near =
    smoothstep(0.7, 1.9, depth) * (0.42 + 0.58 * smoothstep(1.8, 8, depth));
  const edge = far ? smoothstep(FAR_MIN_DEPTH, FAR_MIN_DEPTH + 3, depth) : 1;
  const distant = 1 - smoothstep(FAR - 3, FAR, depth);
  return fog * near * edge * distant;
}

export function depthFog(depth: number) {
  return clamp(1 - Math.exp(-FOG * Math.max(depth - 1.5, 0)), 0, 0.5);
}

export function clearKeep(x: number, y: number, zones: readonly Rect[]) {
  let keep = 1;
  for (const zone of zones) {
    const dx = Math.max(zone.x - x, 0, x - (zone.x + zone.w));
    const dy = Math.max(zone.y - y, 0, y - (zone.y + zone.h));
    const away = Math.hypot(dx, dy);
    keep = Math.min(
      keep,
      CLEAR_FLOOR + (1 - CLEAR_FLOOR) * smoothstep(0, CLEAR_FEATHER, away),
    );
  }
  return keep;
}

export function surgeEnvelope(progress: number) {
  if (progress <= 0 || progress >= 1) return 0;
  const rise = Math.sin(Math.PI * progress);
  return rise * rise;
}

export function travelRate(surge: number) {
  return TRAVEL_SPEED * (1 + SURGE_SPEED * surge);
}

interface Frame {
  focal: number;
  unitX: number;
  unitY: number;
  sway: { x: number; y: number };
  camera: { x: number; y: number };
}

function frameOf(ctx: Ctx): Frame {
  const focal = focalFor(ctx.rect);
  const t = ctx.t;
  return {
    focal,
    unitX: (ctx.rect.w / 2) * (REFERENCE_DEPTH / focal),
    unitY: (ctx.rect.h / 2) * (REFERENCE_DEPTH / focal),
    sway: ctx.still
      ? { x: 0, y: 0 }
      : { x: 0.24 * Math.sin(t * 0.19 + 1), y: 0.16 * Math.sin(t * 0.23 + 2) },
    camera: pathPoint(ctx.travel),
  };
}

const slots: DepthSlot[] = [];

function slotFor(order: number) {
  return (slots[order] ??= depthSlot(order));
}

export function createDepthPose(): PoseFn {
  let seen: Ctx | undefined;
  let frame: Frame;
  return (item: FieldItem, _home, ctx: Ctx): Pose => {
    if (seen !== ctx) {
      seen = ctx;
      frame = frameOf(ctx);
    }
    const { focal, unitX, unitY, sway, camera } = frame;
    const slot = slotFor(item.order);
    const { depth, lap } = depthAt(slot, ctx.travel, ctx.far);
    const t = ctx.t;
    const spot = pathPoint(ctx.travel + depth);
    const angle = slot.theta + lap * 2.399 + slot.orbit * t;
    const drift = ctx.still
      ? [0, 0]
      : [
          slot.amp[0] * Math.sin(t * slot.rate[0] + slot.phase[0]),
          slot.amp[1] * Math.sin(t * slot.rate[1] + slot.phase[1]),
        ];
    const worldX =
      spot.x -
      camera.x +
      Math.cos(angle) * slot.ring * unitX +
      drift[0] -
      sway.x -
      ctx.pointer.x * POINTER_REACH;
    const worldY =
      spot.y -
      camera.y +
      Math.sin(angle) * slot.ring * unitY +
      drift[1] -
      sway.y -
      ctx.pointer.y * POINTER_REACH * 0.7;
    const x = ctx.rect.w / 2 + (worldX * focal) / depth;
    const y = ctx.rect.h / 2 + (worldY * focal) / depth;
    const width = (CARD_UNITS * slot.size * focal) / depth;
    const gain = (ctx.far ? FAR_GAIN : GAIN) * (1 + SURGE_LIFT * ctx.surge);
    const focus = (1 - nearSoftness(depth)) * (1 - farSoftness(depth));
    const alpha =
      depthOpacity(depth, ctx.far) *
      gain *
      (1 + FOCUS_LIFT * focus) *
      clearKeep(x, y, ctx.clear);
    return {
      u: x / ctx.rect.w,
      v: y / ctx.rect.h,
      z: clamp(1.3 - ((depth - NEAR) / CYCLE) * 1.3, 0, 1.3),
      o: clamp(alpha, 0, 1),
      s: width / CARD_PIXELS,
      r:
        ((slot.roll + 0.1 * Math.sin(t * slot.wobble + slot.phase[0])) * 180) /
        Math.PI,
      exact: true,
      yaw:
        slot.yaw -
        clamp((Math.cos(angle) * slot.ring) / 2.2, -1, 1) * 24 +
        8 * Math.sin(t * slot.wobble + slot.phase[1]),
      pitch:
        slot.pitch +
        clamp((Math.sin(angle) * slot.ring) / 2.2, -1, 1) * 11 +
        4.5 * Math.sin(t * slot.wobble * 0.8 + slot.phase[2]),
      fog: depthFog(depth),
    };
  };
}
