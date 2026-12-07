import {
  contrastRing,
  EDGE_TEXELS,
  linearToSrgb,
  meanEmission,
  srgbToLinear,
  type Emitter,
  type Linear,
} from "./edgeColors";
import { applyPassingShadow, type PassingShadow } from "./passingShadow";

export interface RadianceRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface RadianceGeometry {
  width: number;
  height: number;
  rect: RadianceRect;
  cornerRadius: number;
}

export interface Guard {
  x: number;
  y: number;
  width: number;
  height: number;
  cap: number;
}

export interface Lobe {
  scale: number;
  weight: number;
  gaussian: boolean;
  breathing: number;
}

export const LOBES: readonly Lobe[] = [
  { scale: 0.02, weight: 0.9, gaussian: true, breathing: 0.35 },
  { scale: 0.06, weight: 0.5, gaussian: true, breathing: 0.6 },
  { scale: 0.15, weight: 0.48, gaussian: false, breathing: 0.8 },
  { scale: 0.35, weight: 0.13, gaussian: false, breathing: 0.8 },
];

export const LOBE_COUNT = LOBES.length;
export const MOD_TEXELS = EDGE_TEXELS;
export const EXPOSURE = 1;
export const RING_RANGE = 2;
export const INTERIOR_MARGIN = 6;
export const STATIC_TIME = 11.3;
export const DITHER_GATE = 4000;
export const MAX_GUARDS = 8;
export const GUARD_PAD = 8;
export const GUARD_FEATHER = 300;

const LOGISTIC_SLOPE = 1.702;
const MIN_RING_BLUR = 7;
const POOL_GAIN = 0.045;
const POOL_SPREAD = 0.9;
const POOL_DROP = 0.08;
const POOL_FLOOR = 0.4;
const STRENGTH_LOW = 0.68;
const STRENGTH_SPAN = 0.64;
const REACH_LOW = 0.8;
const REACH_SPAN = 0.5;
const TAU = Math.PI * 2;

function fract(value: number): number {
  return value - Math.floor(value);
}

function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

export function smoothstep(low: number, high: number, value: number): number {
  const t = clamp01((value - low) / (high - low));
  return t * t * (3 - 2 * t);
}

function hash(seed: number): number {
  let p = fract(seed * 0.1031);
  p *= p + 33.33;
  p *= p + p;
  return fract(p);
}

function lattice(cell: number, step: number, cells: number, seed: number) {
  const wrapped = ((cell % cells) + cells) % cells;
  return hash(wrapped * 57.3 + step * 131.7 + seed * 977.1);
}

function valueNoise(
  around: number,
  time: number,
  cells: number,
  period: number,
  seed: number,
): number {
  const x = fract(around) * cells;
  const y = time / period;
  const cell = Math.floor(x);
  const step = Math.floor(y);
  const fx = x - cell;
  const fy = y - step;
  const sx = fx * fx * fx * (fx * (fx * 6 - 15) + 10);
  const sy = fy * fy * fy * (fy * (fy * 6 - 15) + 10);
  const a = lattice(cell, step, cells, seed);
  const b = lattice(cell + 1, step, cells, seed);
  const c = lattice(cell, step + 1, cells, seed);
  const d = lattice(cell + 1, step + 1, cells, seed);
  return a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy;
}

const DRIFT_BASE = 0.012;
const DRIFT_SWINGS = [
  { period: 7.3, amount: 0.008, phase: 1.1 },
  { period: 11.1, amount: 0.005, phase: 0.4 },
];

export function drift(time: number): number {
  let travelled = DRIFT_BASE * time;
  for (const swing of DRIFT_SWINGS) {
    const rate = TAU / swing.period;
    travelled += (swing.amount / rate) * Math.sin(rate * time + swing.phase);
  }
  return travelled;
}

export function strengthAt(around: number, time: number): number {
  const noise = valueNoise(around - drift(time), time, 5, 7, 1);
  return STRENGTH_LOW + STRENGTH_SPAN * smoothstep(0.1, 0.9, noise);
}

export function reachAt(around: number, time: number): number {
  const noise = valueNoise(around - drift(time * 0.8), time, 4, 9, 2);
  return REACH_LOW + REACH_SPAN * smoothstep(0.1, 0.9, noise);
}

export function fillModulation(time: number, table: Uint8Array) {
  for (let texel = 0; texel < MOD_TEXELS; texel++) {
    const around = (texel + 0.5) / MOD_TEXELS;
    table[texel * 4] = Math.round((strengthAt(around, time) - 0.5) * 255);
    table[texel * 4 + 1] = Math.round((reachAt(around, time) - 0.5) * 255);
    table[texel * 4 + 2] = 0;
    table[texel * 4 + 3] = 255;
  }
}

export function createModulation(time: number): Uint8Array {
  const table = new Uint8Array(MOD_TEXELS * 4);
  fillModulation(time, table);
  return table;
}

export interface RadianceScene {
  geometry: RadianceGeometry;
  perimeter: number;
  shortSide: number;
  radius: number;
  scales: Float32Array;
  weights: Float32Array;
  rings: Uint8Array;
  poolColour: Linear;
  poolWeight: number;
  poolSpread: number;
  poolDrop: number;
  guards: Guard[];
}

function blurRing(ring: Float32Array, sigmaTexels: number): Float32Array {
  const reach = Math.min(EDGE_TEXELS / 2, Math.ceil(sigmaTexels * 3));
  if (reach < 1) return ring.slice();
  const kernel = new Float32Array(reach * 2 + 1);
  let total = 0;
  for (let offset = -reach; offset <= reach; offset++) {
    const weight = Math.exp(-0.5 * (offset / sigmaTexels) ** 2);
    kernel[offset + reach] = weight;
    total += weight;
  }
  const blurred = new Float32Array(ring.length);
  for (let texel = 0; texel < EDGE_TEXELS; texel++) {
    for (let channel = 0; channel < 3; channel++) {
      let sum = 0;
      for (let offset = -reach; offset <= reach; offset++) {
        const neighbour = (texel + offset + EDGE_TEXELS * 2) % EDGE_TEXELS;
        sum += ring[neighbour * 3 + channel] * kernel[offset + reach];
      }
      blurred[texel * 3 + channel] = sum / total;
    }
  }
  return blurred;
}

function encodeRing(ring: Float32Array, target: Float32Array, offset: number) {
  for (let index = 0; index < ring.length; index++)
    target[offset + index] = Math.sqrt(Math.min(1, ring[index] / RING_RANGE));
}

export interface SceneShape {
  reach: number;
  gain: number;
  contrast: number;
}

export const DEFAULT_SHAPE: SceneShape = { reach: 1, gain: 1, contrast: 1 };

export const LAYER_VALUES = LOBE_COUNT * EDGE_TEXELS * 3;

export function ringLayers(
  geometry: RadianceGeometry,
  emitter: Emitter,
): Float32Array {
  const { rect } = geometry;
  const shortSide = Math.min(rect.width, rect.height);
  const perimeter = 2 * (rect.width + rect.height);
  const layers = new Float32Array(LAYER_VALUES);
  LOBES.forEach((lobe, index) => {
    const span = lobe.scale * shortSide;
    const sigma = Math.max(MIN_RING_BLUR, (span / perimeter) * EDGE_TEXELS);
    encodeRing(blurRing(emitter.ring, sigma), layers, index * EDGE_TEXELS * 3);
  });
  return layers;
}

export function composeScene(
  geometry: RadianceGeometry,
  layers: Float32Array,
  poolColour: Linear,
  guards: Guard[] = [],
  shape: SceneShape = DEFAULT_SHAPE,
): RadianceScene {
  const { rect, width, height } = geometry;
  const shortSide = Math.min(rect.width, rect.height);
  const perimeter = 2 * (rect.width + rect.height);
  const radius = Math.min(geometry.cornerRadius, shortSide / 2);
  const scales = new Float32Array(LOBE_COUNT);
  const weights = new Float32Array(LOBE_COUNT);
  LOBES.forEach((lobe, index) => {
    scales[index] = lobe.scale * shortSide * shape.reach;
    weights[index] = lobe.weight * EXPOSURE * shape.gain;
  });
  const rings = new Uint8Array(LAYER_VALUES);
  for (let index = 0; index < LAYER_VALUES; index++)
    rings[index] = Math.round(Math.min(1, Math.max(0, layers[index])) * 255);
  const coverage = (rect.width * rect.height) / (width * height);
  const spread = Math.max(
    POOL_SPREAD * shortSide,
    POOL_FLOOR * Math.min(width, height),
  );
  return {
    geometry,
    perimeter,
    shortSide,
    radius,
    scales,
    weights,
    rings,
    poolColour,
    poolWeight: POOL_GAIN * smoothstep(0.85, 0.45, coverage),
    poolSpread: spread,
    poolDrop: POOL_DROP * shortSide,
    guards: guards.slice(0, MAX_GUARDS),
  };
}

export function buildScene(
  geometry: RadianceGeometry,
  source: Emitter,
  guards: Guard[] = [],
  shape: SceneShape = DEFAULT_SHAPE,
): RadianceScene {
  const emitter = {
    ...source,
    ring: contrastRing(source.ring, shape.contrast),
  };
  return composeScene(
    geometry,
    ringLayers(geometry, emitter),
    meanEmission(emitter),
    guards,
    shape,
  );
}

function wrapTexel(index: number): number {
  return ((index % EDGE_TEXELS) + EDGE_TEXELS) % EDGE_TEXELS;
}

function sampleRing(
  rings: Uint8Array,
  lobe: number,
  around: number,
  out: Float32Array,
) {
  const position = around * EDGE_TEXELS - 0.5;
  const base = Math.floor(position);
  const blend = position - base;
  const first = wrapTexel(base) * 3;
  const second = wrapTexel(base + 1) * 3;
  const row = lobe * EDGE_TEXELS * 3;
  for (let channel = 0; channel < 3; channel++) {
    const encoded =
      (rings[row + first + channel] * (1 - blend) +
        rings[row + second + channel] * blend) /
      255;
    out[channel] = encoded * encoded * RING_RANGE;
  }
}

function sampleModulation(table: Uint8Array, around: number, channel: number) {
  const position = around * MOD_TEXELS - 0.5;
  const base = Math.floor(position);
  const blend = position - base;
  const first = wrapTexel(base);
  const second = wrapTexel(base + 1);
  const encoded =
    (table[first * 4 + channel] * (1 - blend) +
      table[second * 4 + channel] * blend) /
    255;
  return 0.5 + encoded;
}

function roundedDistance(
  qx: number,
  qy: number,
  halfWidth: number,
  halfHeight: number,
  radius: number,
): number {
  const ex = Math.abs(qx) - (halfWidth - radius);
  const ey = Math.abs(qy) - (halfHeight - radius);
  return (
    Math.hypot(Math.max(ex, 0), Math.max(ey, 0)) +
    Math.min(Math.max(ex, ey), 0) -
    radius
  );
}

function perimeterParam(
  scene: RadianceScene,
  qx: number,
  qy: number,
  halfWidth: number,
  halfHeight: number,
): number {
  const { radius } = scene;
  const { width, height } = scene.geometry.rect;
  const innerX = halfWidth - radius;
  const innerY = halfHeight - radius;
  const ax = Math.abs(qx);
  const ay = Math.abs(qy);
  const arc = radius * 2;
  let travelled: number;
  if (ax <= innerX) {
    travelled = qy < 0 ? halfWidth + qx : width + height + halfWidth - qx;
  } else if (ay <= innerY) {
    travelled =
      qx > 0 ? width + halfHeight + qy : 2 * width + height + halfHeight - qy;
  } else {
    const dx = ax - innerX;
    const dy = ay - innerY;
    const quarter = Math.PI / 2;
    if (qx > 0 && qy < 0) {
      travelled = halfWidth + innerX + (Math.atan2(dx, dy) / quarter) * arc;
    } else if (qx > 0) {
      travelled =
        width + halfHeight + innerY + (Math.atan2(dy, dx) / quarter) * arc;
    } else if (qy > 0) {
      travelled =
        width +
        height +
        halfWidth +
        innerX +
        (Math.atan2(dx, dy) / quarter) * arc;
    } else {
      travelled =
        2 * width +
        height +
        halfHeight +
        innerY +
        (Math.atan2(dy, dx) / quarter) * arc;
    }
  }
  return fract(travelled / scene.perimeter);
}

function lobeResponse(lobe: Lobe, gap: number, scale: number): number {
  if (lobe.gaussian) return 1 / (1 + Math.exp((LOGISTIC_SLOPE * gap) / scale));
  return 0.5 * Math.exp(-gap / scale);
}

export function radianceAt(
  scene: RadianceScene,
  table: Uint8Array,
  x: number,
  y: number,
  out: Float32Array,
  scratch: Float32Array = new Float32Array(3),
  shade?: PassingShadow,
): void {
  out[0] = out[1] = out[2] = 0;
  const { rect } = scene.geometry;
  const halfWidth = rect.width / 2;
  const halfHeight = rect.height / 2;
  const qx = x - (rect.x + halfWidth);
  const qy = y - (rect.y + halfHeight);
  const distance = roundedDistance(qx, qy, halfWidth, halfHeight, scene.radius);
  if (distance <= -INTERIOR_MARGIN) return;

  const around = perimeterParam(scene, qx, qy, halfWidth, halfHeight);
  const strength = sampleModulation(table, around, 0);
  const reach = sampleModulation(table, around, 1);
  const gap = Math.max(distance, 0);

  for (let index = 0; index < LOBE_COUNT; index++) {
    const lobe = LOBES[index];
    const response = lobeResponse(lobe, gap, scene.scales[index] * reach);
    const breathing = 1 + lobe.breathing * (strength - 1);
    const gain = scene.weights[index] * response * breathing;
    sampleRing(scene.rings, index, around, scratch);
    out[0] += gain * scratch[0];
    out[1] += gain * scratch[1];
    out[2] += gain * scratch[2];
  }

  const poolDistance = roundedDistance(
    qx,
    qy - scene.poolDrop,
    halfWidth,
    halfHeight,
    scene.radius,
  );
  const poolReach = Math.max(poolDistance, 0) / scene.poolSpread;
  const pool = scene.poolWeight * Math.exp(-0.5 * poolReach * poolReach);
  out[0] += pool * scene.poolColour[0];
  out[1] += pool * scene.poolColour[1];
  out[2] += pool * scene.poolColour[2];

  const fade = smoothstep(-INTERIOR_MARGIN, 0, distance);
  out[0] *= fade;
  out[1] *= fade;
  out[2] *= fade;
  applyPassingShadow(out, x, y, shade);
}

function interleavedNoise(x: number, y: number): number {
  return fract(52.9829189 * fract(0.06711056 * x + 0.00583715 * y));
}

export function ditherAt(x: number, y: number): number {
  return (
    (interleavedNoise(x, y) +
      interleavedNoise(x + 5.588238, y + 5.588238) -
      1) /
    255
  );
}

function guardFactor(
  guards: Guard[],
  x: number,
  y: number,
  brightness: number,
): number {
  let factor = 1;
  for (const guard of guards) {
    const dx = Math.max(
      Math.abs(x - (guard.x + guard.width / 2)) - (guard.width / 2 + GUARD_PAD),
      0,
    );
    const dy = Math.max(
      Math.abs(y - (guard.y + guard.height / 2)) -
        (guard.height / 2 + GUARD_PAD),
      0,
    );
    const weight = 1 - smoothstep(0, GUARD_FEATHER, Math.hypot(dx, dy));
    factor = Math.min(factor, 1 - weight);
  }
  return factor;
}

export function toneMap(
  light: Float32Array,
  out: Float32Array,
  guards: Guard[] = [],
  x = 0,
  y = 0,
) {
  const peak = Math.max(light[0], light[1], light[2]);
  let scale = peak > 1e-6 ? 1 / (1 + peak) : 0;
  if (guards.length && scale > 0) {
    const brightness =
      scale * (light[0] * 0.2126 + light[1] * 0.7152 + light[2] * 0.0722);
    scale *= guardFactor(guards, x, y, brightness);
  }
  out[0] = linearToSrgb(light[0] * scale);
  out[1] = linearToSrgb(light[1] * scale);
  out[2] = linearToSrgb(light[2] * scale);
}

export function shadeSrgb(
  scene: RadianceScene,
  table: Uint8Array,
  x: number,
  y: number,
  pixelX: number,
  pixelY: number,
  out: Float32Array,
  scratch: Float32Array,
  shade?: PassingShadow,
) {
  radianceAt(scene, table, x, y, out, scratch, shade);
  const peak = Math.max(out[0], out[1], out[2]);
  const gate = Math.min(1, (peak / (1 + peak)) * DITHER_GATE);
  toneMap(out, out, scene.guards, x, y);
  const noise = ditherAt(pixelX, pixelY) * gate;
  out[0] = clamp01(out[0] + noise);
  out[1] = clamp01(out[1] + noise);
  out[2] = clamp01(out[2] + noise);
}

export function renderRadiance(
  scene: RadianceScene,
  table: Uint8Array,
  width: number,
  height: number,
  scale: number,
  target: Float32Array,
  shade?: PassingShadow,
) {
  const colour = new Float32Array(3);
  const scratch = new Float32Array(3);
  for (let row = 0; row < height; row++) {
    for (let column = 0; column < width; column++) {
      shadeSrgb(
        scene,
        table,
        (column + 0.5) / scale,
        (row + 0.5) / scale,
        column + 0.5,
        row + 0.5,
        colour,
        scratch,
        shade,
      );
      const offset = (row * width + column) * 3;
      target[offset] = colour[0];
      target[offset + 1] = colour[1];
      target[offset + 2] = colour[2];
    }
  }
}

export function linearLuminance(srgb: ArrayLike<number>, offset = 0): number {
  const r = srgbToLinear(srgb[offset]);
  const g = srgbToLinear(srgb[offset + 1]);
  const b = srgbToLinear(srgb[offset + 2]);
  return r * 0.2126 + g * 0.7152 + b * 0.0722;
}
