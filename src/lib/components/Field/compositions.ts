import { createDepthPose } from "./depth";
import type {
  CompositionName,
  Ctx,
  FieldItem,
  Home,
  Pose,
  PoseFn,
  Rect,
} from "./types";

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const ease = (t: number) => t * t * (3 - 2 * t);

function jitter(i: number, salt: number) {
  const x = Math.sin(i * 91.7 + salt * 17.3) * 9301.17;
  return x - Math.floor(x) - 0.5;
}

export function layoutHomes(items: FieldItem[], aspect: number): Home[] {
  const n = items.length;
  const cols = Math.max(3, Math.round(Math.sqrt(n * aspect)));
  const rows = Math.ceil(n / cols);
  const cells: { c: number; r: number }[] = [];
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) cells.push({ c, r });
  }
  const byRank = items
    .map((item, i) => ({ item, i }))
    .sort((a, b) => a.item.rank - b.item.rank);
  const cellOrder = cells
    .map((cell, k) => ({ cell, k, key: jitter(k, 5) }))
    .sort((a, b) => a.key - b.key)
    .slice(0, n)
    .sort((a, b) => a.k - b.k);
  const depthOrder = items
    .map((item, i) => ({
      i,
      k: Math.abs(jitter(item.order, 11)) + item.rank * 0.01,
    }))
    .sort((a, b) => a.k - b.k);
  const depth = new Array<number>(n);
  depthOrder.forEach((entry, place) => {
    const q = place / Math.max(1, n - 1);
    depth[entry.i] = 0.16 + 0.84 * Math.pow(q, 1.35);
  });
  const homes = new Array<Home>(n);
  byRank.forEach((entry, k) => {
    const cell = cellOrder[k].cell;
    const stagger = cell.c % 2 ? 0.18 : -0.12;
    const u = (cell.c + 0.5 + jitter(entry.i, 1) * 0.7) / cols;
    const v = (cell.r + 0.5 + stagger + jitter(entry.i, 2) * 0.6) / rows;
    homes[entry.i] = {
      u: clamp(u, 0.05, 0.95),
      v: clamp(v, 0.06, 0.94),
      z: depth[entry.i],
      i: entry.i,
      n,
    };
  });
  return homes;
}

export const CLUSTER_CENTERS: readonly (readonly [number, number])[] = [
  [0.3, 0.27],
  [0.72, 0.28],
  [0.3, 0.74],
  [0.72, 0.73],
];

export const AXIS_ENDS = {
  wide: { from: [0.24, 0.74], to: [0.8, 0.26] },
  tall: { from: [0.2, 0.72], to: [0.8, 0.3] },
} as const;

export const LIGHT_POINTS = {
  wide: { here: [0.5, 0.56], near: [0.84, 0.24], far: [0.16, 0.2] },
  tall: { here: [0.5, 0.62], near: [0.86, 0.3], far: [0.14, 0.26] },
} as const;

const isWide = (rect: Rect) => rect.w / rect.h > 1;

export function lightPoints(rect: Rect) {
  return isWide(rect) ? LIGHT_POINTS.wide : LIGHT_POINTS.tall;
}

const drift: PoseFn = (_item, home) => ({
  u: home.u,
  v: home.v,
  z: home.z,
  o: 0.86,
});

export function clusterSpot(
  item: FieldItem,
  group: number,
  groupIndex: number,
  rect: Rect,
) {
  const [cx, cy] = CLUSTER_CENTERS[group];
  const angle = groupIndex * 2.399 + item.order * 0.3;
  const span = Math.min(rect.w, rect.h);
  const radius =
    (groupIndex === 0 ? 0 : 0.085 + 0.082 * Math.sqrt(groupIndex)) * span;
  return {
    u: cx + (Math.cos(angle) * radius) / rect.w,
    v: cy + (Math.sin(angle) * radius) / rect.h,
  };
}

const clusters: PoseFn = (item, home, ctx) => ({
  ...clusterSpot(item, item.group, item.groupIndex, ctx.rect),
  z: home.z,
  o: 0.88,
  s: 0.88,
});

const stack: PoseFn = (item, home) => ({
  u: 0.5 + (((item.order * 13) % 7) - 3) * 0.0035,
  v: 0.46 + item.order * 0.0028,
  z: 0.9 - (item.order * 0.3) / Math.max(1, home.n - 1),
  o: 0.98,
  s: 1.12,
  r: (((item.order * 37) % 11) - 5) * 0.45,
  sway: 0,
});

const axis: PoseFn = (item, _home, ctx) => {
  const ends = isWide(ctx.rect) ? AXIS_ENDS.wide : AXIS_ENDS.tall;
  const t = item.age;
  const fresh = 1 - t;
  const side = item.order % 2 ? 1 : -1;
  const wiggle = side * (0.05 + 0.04 * fresh);
  const live = ctx.still ? 0 : Math.sin(ctx.t * 0.12 + item.phase) * 0.012;
  return {
    u: lerp(ends.from[0], ends.to[0], t) + wiggle * 0.6,
    v: lerp(ends.from[1], ends.to[1], t) + wiggle * 0.8 + live,
    z: 0.2 + 0.7 * Math.pow(fresh, 0.8),
    o: 0.34 + 0.66 * Math.pow(fresh, 0.7),
  };
};

const TRAVEL_SECONDS = 2.4;
const CYCLE_SECONDS = 5.6;

const lights: PoseFn = (item, home, ctx) => {
  if (item.order % 2 !== 0) {
    return { u: home.u, v: home.v, z: home.z * 0.45, o: 0.2 };
  }
  const points = lightPoints(ctx.rect);
  const relayed = item.order % 4 === 2;
  const target = relayed ? points.far : points.near;
  const inbound = item.order % 8 >= 4;
  const from = inbound ? target : points.here;
  const to = inbound ? points.here : target;
  const local = ctx.still
    ? -1
    : (((ctx.t - item.rank * 1.3) % CYCLE_SECONDS) + CYCLE_SECONDS) %
      CYCLE_SECONDS;
  if (local > TRAVEL_SECONDS || local < 0) {
    return { u: home.u, v: home.v, z: home.z * 0.45, o: 0.22 };
  }
  const p = clamp(local / TRAVEL_SECONDS);
  const e = ease(p);
  return {
    u: lerp(from[0], to[0], e),
    v: lerp(from[1], to[1], e) - Math.sin(Math.PI * p) * 0.07,
    z: 0.62,
    o: Math.sin(Math.PI * p) * 0.95,
    s: 0.62,
    sway: 0.2,
  };
};

const INNER_SHARE = 0.36;
const RING_RADIUS = [0.3, 0.44] as const;

const rings: PoseFn = (_item, home, ctx) => {
  const innerCount = Math.max(1, Math.round(home.n * INNER_SHARE));
  const ring = home.i < innerCount ? 0 : 1;
  const count = ring === 0 ? innerCount : Math.max(1, home.n - innerCount);
  const place = ring === 0 ? home.i : home.i - innerCount;
  const turn = ctx.still ? 0 : ctx.t * 0.025 * (ring === 0 ? 1 : -1);
  const angle = (place / count) * Math.PI * 2 + ring * 0.5 + turn;
  const span = Math.min(ctx.rect.w, ctx.rect.h) * RING_RADIUS[ring];
  return {
    u: 0.5 + (Math.cos(angle) * span) / ctx.rect.w,
    v: 0.5 + (Math.sin(angle) * span) / ctx.rect.h,
    z: 0.5 + ring * 0.2,
    o: 0.6,
    sway: 0.6,
  };
};

const spaceDepth = createDepthPose();

const POSES: Record<CompositionName, PoseFn> = {
  drift,
  clusters,
  stack,
  axis,
  lights,
  rings,
  "space-depth": spaceDepth,
};

export function composedPose(
  name: CompositionName,
  item: FieldItem,
  home: Home,
  ctx: Ctx,
  focus: ReadonlySet<string>,
): Pose {
  const pose = POSES[name](item, home, ctx);
  if (focus.size === 0) return pose;
  if (focus.has(item.id)) {
    return { ...pose, z: 1.3, o: 1, s: (pose.s ?? 1) * 1.24 };
  }
  return { ...pose, z: Math.min(pose.z, 0.8), o: pose.o * 0.4 };
}
