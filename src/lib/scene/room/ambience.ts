export const LOOP_SECONDS = 16;
const TAU = 2 * Math.PI;

type Triple = readonly [number, number, number] | readonly number[];

export interface RainTable {
  passes_per_loop: number;
  length: number;
  alpha: number;
  slope: number;
  span: number;
  steps: number;
  x: readonly number[];
  y0: readonly number[];
  len_scale: readonly number[];
  alpha_scale: readonly number[];
  colour: Triple;
}

export interface RippleTable {
  x: readonly number[];
  y: readonly number[];
  start: readonly number[];
  life: readonly number[];
  reach: readonly number[];
  colour: Triple;
}

export interface AmbienceTables {
  loop_seconds: number;
  rain_far: RainTable;
  rain_near: RainTable;
  ripples: RippleTable;
  glints: { items: readonly (readonly number[])[]; colour: Triple };
  steam: { puffs: readonly (readonly number[])[]; colour: Triple };
  motes: {
    centre: readonly (readonly number[])[];
    radius: readonly (readonly number[])[];
    cycles: readonly (readonly number[])[];
    phase: readonly (readonly number[])[];
    twinkle: readonly number[];
    twinkle_phase: readonly number[];
    colour: Triple;
  };
  chain_drips: {
    x: number;
    drops: readonly (readonly number[])[];
    thread_starts: readonly number[];
    thread_top_y: number;
    thread_end_y: number;
    dash_colour: Triple;
    glint_colour: Triple;
  };
  leaves: {
    items: readonly {
      sprite: string;
      start: number;
      x0: number;
      y0: number;
      drift: number;
      fall: number;
      phase: number;
      life: number;
      spin: number;
    }[];
  };
  branch: { anchor: readonly number[]; degrees: number };
  deck_back_edge: {
    y_at_x0: number;
    x0: number;
    slope: number;
    x_clamp: readonly number[];
  };
}

export function mod(value: number, period: number): number {
  return value - Math.floor(value / period) * period;
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = Math.min(1, Math.max(0, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

function keep(index: number, thin: boolean): boolean {
  return !thin || index % 2 === 0;
}

export function rainStreaks(
  table: RainTable,
  u: number,
  thin = false,
): Float32Array {
  const speed = (table.passes_per_loop * table.span) / LOOP_SECONDS;
  const out = new Float32Array(table.x.length * 4);
  let n = 0;
  for (let i = 0; i < table.x.length; i += 1) {
    if (!keep(i, thin)) continue;
    out[n++] = table.x[i];
    out[n++] = mod(table.y0[i] + speed * u, table.span) - table.length;
    out[n++] = table.length * table.len_scale[i];
    out[n++] = table.alpha * table.alpha_scale[i];
  }
  return out.subarray(0, n);
}

const RING_DELAYS = [
  [0, 1],
  [0.32, 0.55],
] as const;

export function rippleRings(table: RippleTable, u: number): Float32Array {
  const out: number[] = [];
  for (let i = 0; i < table.x.length; i += 1) {
    const age = mod(u - table.start[i], LOOP_SECONDS);
    if (age > table.life[i]) continue;
    for (const [delay, weight] of RING_DELAYS) {
      const phase = (age - delay) / table.life[i];
      if (phase < 0 || phase >= 1) continue;
      const radius = table.reach[i] * (1 - (1 - phase) ** 2);
      out.push(
        table.x[i],
        table.y[i],
        radius,
        0.8 * (1 - phase) ** 1.5 * weight,
      );
    }
  }
  return new Float32Array(out);
}

export const SPOT_STRIDE = 9;
export const SPOT_GLINT = 0;
export const SPOT_STEAM = 1;
export const SPOT_MOTE = 2;
export const SPOT_DASH = 3;
export const SPOT_DRIP_GLINT = 4;

export interface SpotBatch {
  data: Float32Array;
  count: number;
}

function batch(values: number[]): SpotBatch {
  return { data: new Float32Array(values), count: values.length / SPOT_STRIDE };
}

export function joinSpots(...batches: SpotBatch[]): SpotBatch {
  const data = new Float32Array(batches.reduce((n, b) => n + b.data.length, 0));
  let at = 0;
  for (const b of batches) {
    data.set(b.data, at);
    at += b.data.length;
  }
  return { data, count: batches.reduce((n, b) => n + b.count, 0) };
}

export function glintSpots(tables: AmbienceTables, u: number): SpotBatch {
  const out: number[] = [];
  for (const [x, y, cycles, phase, halfWidth] of tables.glints.items) {
    const strength =
      Math.max(0, Math.sin((TAU * cycles * u) / LOOP_SECONDS + phase)) ** 6 *
      0.55;
    if (strength <= 0.02) continue;
    const x0 = Math.trunc(x - halfWidth);
    const x1 = Math.trunc(x + halfWidth) + 1;
    out.push(x0, y, x1, y + 1, SPOT_GLINT, strength, 0, 0, 0);
  }
  return batch(out);
}

export const STEAM_FADE_SECONDS = 1.5;

export type SteamStrength = (age: number) => number;

export class SteamGate {
  private on = -Infinity;
  private off: number | null = null;
  private previous: readonly [number, number] | null = null;

  static pinned(phase: string, seconds: number, since: number): SteamGate {
    const gate = new SteamGate();
    if (phase === "arrival") gate.off = seconds - since;
    if (phase === "resting") gate.on = seconds - since;
    return gate;
  }

  track(wanted: boolean, seconds: number): this {
    if (!wanted && this.off === null) this.off = seconds;
    else if (wanted && this.off !== null) {
      this.previous = [this.on, this.off];
      this.on = seconds;
      this.off = null;
    }
    return this;
  }

  strength(birth: number, now: number): number {
    const fading = (off: number) =>
      1 - smoothstep(0, STEAM_FADE_SECONDS, now - off);
    if (birth >= this.on && (this.off === null || birth < this.off))
      return this.off === null ? 1 : fading(this.off);
    const previous = this.previous;
    if (previous && birth >= previous[0] && birth < previous[1])
      return fading(previous[1]);
    return 0;
  }
}

export function steamSpots(
  tables: AmbienceTables,
  u: number,
  thin = false,
  strengthOf: SteamStrength = () => 1,
): SpotBatch {
  const out: number[] = [];
  tables.steam.puffs.forEach(
    ([sx, sy, start, life, phase, wobble, weight], index) => {
      if (!keep(index, thin)) return;
      const age = mod(u - start, LOOP_SECONDS);
      if (age > life) return;
      const gate = strengthOf(age);
      if (gate <= 0) return;
      const a = age / life;
      const x = sx + wobble * Math.sin(TAU * (age / 2.6) + phase) * a + 9 * a;
      const y = sy - 92 * (1 - (1 - a) ** 1.6);
      const radius = 4 + 17 * a;
      const strength =
        0.34 * weight * gate * smoothstep(0, 0.12, a) * (1 - a) ** 1.2;
      const r = Math.trunc(radius * 2.4);
      const x0 = Math.trunc(x) - r;
      const y0 = Math.trunc(y) - r;
      out.push(
        x0,
        y0,
        x0 + 2 * r + 1,
        y0 + 2 * r + 1,
        SPOT_STEAM,
        strength,
        x,
        y,
        radius,
      );
    },
  );
  return batch(out);
}

export function moteSpots(
  tables: AmbienceTables,
  u: number,
  thin = false,
): SpotBatch {
  const m = tables.motes;
  const out: number[] = [];
  m.centre.forEach((centre, i) => {
    if (!keep(i, thin)) return;
    const x =
      centre[0] +
      m.radius[i][0] *
        Math.sin((TAU * m.cycles[i][0] * u) / LOOP_SECONDS + m.phase[i][0]);
    const y =
      centre[1] +
      m.radius[i][1] *
        Math.sin((TAU * m.cycles[i][1] * u) / LOOP_SECONDS + m.phase[i][1]);
    const strength =
      0.1 +
      0.34 *
        Math.max(
          0,
          Math.sin(
            (TAU * m.twinkle[i] * u) / LOOP_SECONDS + m.twinkle_phase[i],
          ),
        ) **
          2;
    const x0 = Math.trunc(x);
    const y0 = Math.trunc(y);
    out.push(x0 - 2, y0 - 2, x0 + 3, y0 + 3, SPOT_MOTE, strength, x, y, 0);
  });
  return batch(out);
}

function dash(
  out: number[],
  x: number,
  y: number,
  length: number,
  strength: number,
) {
  const top = Math.round(y);
  const xi = Math.floor(x);
  out.push(
    xi,
    top - length + 1,
    xi + 2,
    top + 1,
    SPOT_DASH,
    strength,
    x,
    top,
    length,
  );
}

function dripGlint(out: number[], x: number, y: number, strength: number) {
  if (strength <= 0) return;
  const xi = Math.trunc(x);
  const yi = Math.trunc(y);
  out.push(xi - 3, yi - 3, xi + 4, yi + 4, SPOT_DRIP_GLINT, strength, x, y, 0);
}

export function dripSpots(tables: AmbienceTables, u: number): SpotBatch {
  const d = tables.chain_drips;
  const out: number[] = [];
  for (const [yFrom, yTo, start] of d.drops) {
    const age = mod(u - start, LOOP_SECONDS);
    const fall = 0.07 * Math.sqrt(yTo - yFrom) * 0.4 + 0.16;
    if (age < fall) {
      const a = age / fall;
      dash(out, d.x, yFrom + (yTo - yFrom) * a * a, 6, 0.8);
    } else if (age < fall + 0.16) {
      dripGlint(out, d.x + 1, yTo + 3, 0.7 * (1 - (age - fall) / 0.16));
    }
  }
  const top = d.thread_top_y;
  const end = d.thread_end_y;
  for (const start of d.thread_starts) {
    const age = mod(u - start, LOOP_SECONDS);
    if (age < 0.4)
      dash(out, d.x + 0.5, top + ((end - top) * age) / 0.4, 9, 0.55);
    else if (age < 0.56)
      dripGlint(out, d.x + 1, end + 8, 0.6 * (1 - (age - 0.4) / 0.16));
  }
  return batch(out);
}

export interface LeafPose {
  sprite: string;
  x: number;
  y: number;
  angle: number;
  visible: number;
}

export function leafPoses(
  tables: AmbienceTables,
  u: number,
  thin = false,
): LeafPose[] {
  const deck = tables.deck_back_edge;
  const poses: LeafPose[] = [];
  tables.leaves.items.forEach((item, index) => {
    if (!keep(index, thin)) return;
    const age = mod(u - item.start, LOOP_SECONDS);
    if (age > item.life) return;
    const x =
      item.x0 +
      item.drift * age +
      16 * Math.sin(TAU * (age / 3.4 + item.phase));
    const y = item.y0 + item.fall * age;
    const angle =
      38 * Math.sin(TAU * (age / 2.8 + item.phase)) + item.spin * age;
    let visible = smoothstep(0, 0.7, age) * smoothstep(0, 0.9, item.life - age);
    const along = Math.min(Math.max(x, deck.x_clamp[0]), deck.x_clamp[1]);
    const ground = deck.y_at_x0 + deck.slope * (along - deck.x0) - 20;
    visible *= 1 - smoothstep(ground - 40, ground, y);
    if (visible <= 0.01) return;
    poses.push({ sprite: item.sprite, x, y, angle, visible });
  });
  return poses;
}

function waves(
  u: number,
  terms: readonly (readonly [number, number, number])[],
): number {
  return terms.reduce(
    (sum, [amplitude, cycles, phase]) =>
      sum + amplitude * Math.sin((TAU * cycles * u) / LOOP_SECONDS + phase),
    0,
  );
}

export function lampFlicker(u: number): number {
  return waves(u, [
    [0.03, 1, 0.4],
    [0.018, 3, 1.9],
    [0.01, 7, 4.1],
  ]);
}

export function lanternFlicker(u: number): number {
  return waves(u, [
    [0.05, 2, 2.2],
    [0.04, 5, 0.7],
    [0.03, 11, 3.3],
  ]);
}

export function branchDegrees(tables: AmbienceTables, u: number): number {
  return (
    tables.branch.degrees *
    waves(u, [
      [1 / 1.35, 2, 0],
      [0.35 / 1.35, 5, 1.1],
    ])
  );
}
