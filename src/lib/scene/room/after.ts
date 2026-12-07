import { SPOT_MOTE, SPOT_STRIDE, type SpotBatch } from "./ambience";

const TAU = 2 * Math.PI;

type Pair = readonly number[];
type Place = { readonly branch: Pair } | { readonly paper: Pair };

export interface AfterPose {
  readonly name: string;
  readonly faces: number;
  readonly rect: Pair;
  readonly anchor: Pair;
}

export interface AfterScene {
  readonly size: Pair;
  readonly shadow_tint: Pair;
  readonly poses: readonly AfterPose[];
  readonly branch: {
    readonly anchor: Pair;
    readonly far_anchor?: Pair;
    readonly base: { readonly rect: Pair; readonly origin: Pair };
    readonly clusters: readonly {
      readonly rect: Pair;
      readonly origin: Pair;
      readonly pivot: Pair;
      readonly layer?: string;
      readonly softness?: number;
      readonly opacity?: number;
    }[];
  };
}

interface Look {
  readonly scale: number;
  readonly softness: number;
  readonly opacity: number;
}

export interface AfterSegment {
  readonly type: string;
  readonly t0: number;
  readonly t1: number;
  readonly facing: number;
  readonly at?: Pair;
  readonly poses?:
    | readonly (readonly [number, string])[]
    | readonly (readonly (number | string)[])[];
  readonly settle?: { readonly offset: Pair; readonly seconds: number };
  readonly from?: Pair | Place;
  readonly to?: Pair | Place;
  readonly height?: number;
  readonly pose?: string;
  readonly via?: Pair;
  readonly ease?: string;
  readonly start?: Look;
  readonly end?: Look;
  readonly wings?: readonly string[];
  readonly wing_frames?: number;
  readonly brake?: { readonly from: number; readonly poses: readonly string[] };
}

export interface AfterScore {
  readonly loop_seconds: number;
  readonly fps: number;
  readonly near: Look;
  readonly branch: {
    readonly sway_degrees: number;
    readonly sway_terms: readonly Pair[];
    readonly sway_norm: number;
    readonly bounces: readonly {
      readonly t: number;
      readonly degrees: number;
      readonly hz: number;
      readonly decay_seconds: number;
    }[];
    readonly far_sway?: {
      readonly degrees: number;
      readonly terms: readonly Pair[];
      readonly norm: number;
    };
    readonly flutter: readonly {
      readonly degrees: number;
      readonly cycles: Pair;
      readonly phases: Pair;
    }[];
  };
  readonly light: {
    readonly breath: number;
    readonly phase: number;
    readonly shadow_follow: number;
  };
  readonly motes: {
    readonly centre: readonly Pair[];
    readonly radius: readonly Pair[];
    readonly cycles: readonly Pair[];
    readonly phase: readonly Pair[];
    readonly twinkle: Pair;
    readonly twinkle_phase: Pair;
    readonly colour: Pair;
    readonly calm_count: number;
    readonly reach?: number;
    readonly spread?: number;
    readonly gain?: number;
  };
  readonly birds: readonly {
    readonly name: string;
    readonly calm: boolean;
    readonly segments: readonly AfterSegment[];
  }[];
}

export type Affine = [number, number, number, number, number, number];

export interface ShadowElement {
  rect: Pair;
  softness: number;
  opacity: number;
  matrix: Affine;
}

export function loopTime(score: AfterScore, seconds: number): number {
  const rest = seconds % score.loop_seconds;
  return rest < 0 ? rest + score.loop_seconds : rest;
}

function smoothstep(x: number): number {
  const c = Math.min(Math.max(x, 0), 1);
  return c * c * (3 - 2 * c);
}

function lerp(a: number, b: number, u: number): number {
  return a + (b - a) * u;
}

function rotation(centre: Pair, degrees: number): Affine {
  const a = (degrees * Math.PI) / 180;
  const c = Math.cos(a);
  const s = Math.sin(a);
  return [
    c,
    -s,
    centre[0] - c * centre[0] + s * centre[1],
    s,
    c,
    centre[1] - s * centre[0] - c * centre[1],
  ];
}

function translation(offset: Pair): Affine {
  return [1, 0, offset[0], 0, 1, offset[1]];
}

function times(a: Affine, b: Affine): Affine {
  return [
    a[0] * b[0] + a[1] * b[3],
    a[0] * b[1] + a[1] * b[4],
    a[0] * b[2] + a[1] * b[5] + a[2],
    a[3] * b[0] + a[4] * b[3],
    a[3] * b[1] + a[4] * b[4],
    a[3] * b[2] + a[4] * b[5] + a[5],
  ];
}

function apply(m: Affine, p: Pair): [number, number] {
  return [m[0] * p[0] + m[1] * p[1] + m[2], m[3] * p[0] + m[4] * p[1] + m[5]];
}

export function invert(m: Affine): Affine {
  const det = m[0] * m[4] - m[1] * m[3];
  const a = m[4] / det;
  const b = -m[1] / det;
  const d = -m[3] / det;
  const e = m[0] / det;
  return [a, b, -(a * m[2] + b * m[5]), d, e, -(d * m[2] + e * m[5])];
}

export function breath(score: AfterScore, t: number): number {
  const { light } = score;
  return (
    1 + light.breath * Math.sin((TAU * t) / score.loop_seconds + light.phase)
  );
}

function periodicSines(score: AfterScore, t: number, terms: readonly Pair[]) {
  return terms.reduce(
    (sum, [weight, cycles, phase]) =>
      sum + weight * Math.sin((TAU * cycles * t) / score.loop_seconds + phase),
    0,
  );
}

export function farSway(score: AfterScore, t: number): number {
  const sway = score.branch.far_sway;
  return sway
    ? (sway.degrees * periodicSines(score, t, sway.terms)) / sway.norm
    : 0;
}

export function branchAngle(score: AfterScore, t: number): number {
  const b = score.branch;
  let angle =
    (b.sway_degrees * periodicSines(score, t, b.sway_terms)) / b.sway_norm;
  for (const bounce of b.bounces) {
    const since = loopTime(score, t - bounce.t);
    angle +=
      bounce.degrees *
      Math.exp(-since / bounce.decay_seconds) *
      Math.sin(TAU * bounce.hz * since);
  }
  return angle;
}

interface BirdState extends Look {
  pose: string;
  facing: number;
  x: number;
  y: number;
}

function place(scene: AfterScene, where: Place, angle: number): Pair {
  return "branch" in where
    ? apply(rotation(scene.branch.anchor, angle), where.branch)
    : where.paper;
}

function perchState(
  scene: AfterScene,
  score: AfterScore,
  s: AfterSegment,
  t: number,
  angle: number,
): BirdState {
  let [x, y] = s.at!;
  if (s.settle && t - s.t0 < s.settle.seconds) {
    const u = (t - s.t0) / s.settle.seconds;
    const k = Math.sin(Math.PI * u) * (1 - u);
    x += s.settle.offset[0] * k;
    y += s.settle.offset[1] * k;
  }
  const poses = s.poses!.filter(([when]) => (when as number) <= t + 1e-9);
  const [px, py] = apply(rotation(scene.branch.anchor, angle), [x, y]);
  return {
    ...score.near,
    pose: poses[poses.length - 1][1] as string,
    facing: s.facing,
    x: px,
    y: py,
  };
}

function hopState(
  scene: AfterScene,
  score: AfterScore,
  s: AfterSegment,
  t: number,
  angle: number,
): BirdState {
  const u = smoothstep((t - s.t0) / (s.t1 - s.t0));
  const from = s.from as Pair;
  const to = s.to as Pair;
  const rest = [
    lerp(from[0], to[0], u),
    lerp(from[1], to[1], u) - s.height! * 4 * u * (1 - u),
  ];
  const [x, y] = apply(rotation(scene.branch.anchor, angle), rest);
  return { ...score.near, pose: s.pose!, facing: s.facing, x, y };
}

function flyState(
  scene: AfterScene,
  score: AfterScore,
  s: AfterSegment,
  t: number,
  angle: number,
): BirdState {
  const tau = (t - s.t0) / (s.t1 - s.t0);
  const u = s.ease === "out" ? 1 - (1 - tau) ** 2 : tau * tau;
  const p0 = place(scene, s.from as Place, angle);
  const p2 = place(scene, s.to as Place, angle);
  const via = s.via!;
  const w0 = (1 - u) ** 2;
  const w1 = 2 * u * (1 - u);
  const w2 = u * u;
  let pose: string;
  if (s.brake && t >= s.brake.from) {
    const share = (t - s.brake.from) / (s.t1 - s.brake.from);
    const poses = s.brake.poses;
    pose = poses[Math.min(Math.floor(share * poses.length), poses.length - 1)];
  } else {
    const wings = s.wings!;
    const index = Math.floor(((t - s.t0) * score.fps) / s.wing_frames! + 1e-6);
    pose = wings[((index % wings.length) + wings.length) % wings.length];
  }
  const a = s.start!;
  const b = s.end!;
  return {
    pose,
    facing: s.facing,
    x: w0 * p0[0] + w1 * via[0] + w2 * p2[0],
    y: w0 * p0[1] + w1 * via[1] + w2 * p2[1],
    scale: lerp(a.scale, b.scale, u),
    softness: lerp(a.softness, b.softness, u),
    opacity: lerp(a.opacity, b.opacity, u),
  };
}

const STATES: Record<string, typeof perchState> = {
  perch: perchState,
  hop: hopState,
  fly: flyState,
};

export function shadowElements(
  scene: AfterScene,
  score: AfterScore,
  seconds: number,
  calm: boolean,
): ShadowElement[] {
  const t = loopTime(score, seconds);
  const branch = scene.branch;
  const angle = branchAngle(score, t);
  const whole = rotation(branch.anchor, angle);
  const far = rotation(branch.far_anchor ?? branch.anchor, farSway(score, t));
  const near = score.near;
  const elements: ShadowElement[] = [
    {
      rect: branch.base.rect,
      softness: near.softness,
      opacity: 1,
      matrix: times(whole, translation(branch.base.origin)),
    },
  ];
  branch.clusters.forEach((cluster, i) => {
    const f = score.branch.flutter[i];
    const turn =
      (f.degrees *
        (Math.sin((TAU * f.cycles[0] * t) / score.loop_seconds + f.phases[0]) +
          0.5 *
            Math.sin(
              (TAU * f.cycles[1] * t) / score.loop_seconds + f.phases[1],
            ))) /
      1.5;
    elements.push({
      rect: cluster.rect,
      softness: cluster.softness ?? near.softness,
      opacity: cluster.opacity ?? 1,
      matrix: times(
        times(
          cluster.layer === "far" ? far : whole,
          rotation(cluster.pivot, turn),
        ),
        translation(cluster.origin),
      ),
    });
  });
  for (const bird of score.birds) {
    if (calm && !bird.calm) continue;
    const segment = bird.segments.find(s => s.t0 <= t && t < s.t1);
    if (!segment) continue;
    const state = STATES[segment.type](scene, score, segment, t, angle);
    const pose = scene.poses.find(p => p.name === state.pose);
    if (!pose)
      throw new Error(`after score names a missing pose ${state.pose}`);
    const mirror = state.facing * pose.faces < 0 ? -1 : 1;
    const s = state.scale;
    const [ax, ay] = pose.anchor;
    elements.push({
      rect: pose.rect,
      softness: state.softness,
      opacity: state.opacity,
      matrix: [
        s * mirror,
        0,
        state.x - s * mirror * ax,
        0,
        s,
        state.y - s * ay,
      ],
    });
  }
  return elements;
}

export function afterMotes(
  score: AfterScore,
  seconds: number,
  calm: boolean,
): SpotBatch {
  const t = loopTime(score, seconds);
  const m = score.motes;
  const loop = score.loop_seconds;
  const count = calm ? m.calm_count : m.centre.length;
  const reach = m.reach ?? 2;
  const spread = m.spread ?? 1.3;
  const gain = m.gain ?? 1;
  const data = new Float32Array(count * SPOT_STRIDE);
  for (let i = 0; i < count; i += 1) {
    const x =
      m.centre[i][0] +
      m.radius[i][0] *
        Math.sin((TAU * m.cycles[i][0] * t) / loop + m.phase[i][0]);
    const y =
      m.centre[i][1] +
      m.radius[i][1] *
        Math.sin((TAU * m.cycles[i][1] * t) / loop + m.phase[i][1]);
    const twinkle = Math.max(
      0,
      Math.sin((TAU * m.twinkle[i] * t) / loop + m.twinkle_phase[i]),
    );
    const strength = Math.min(gain * (0.1 + 0.34 * twinkle ** 2), 1);
    const x0 = Math.trunc(x);
    const y0 = Math.trunc(y);
    data.set(
      [
        x0 - reach,
        y0 - reach,
        x0 + reach + 1,
        y0 + reach + 1,
        SPOT_MOTE,
        strength,
        x,
        y,
        spread,
      ],
      i * SPOT_STRIDE,
    );
  }
  return { data, count };
}
