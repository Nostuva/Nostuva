import type { DuckRingBirth, DuckWater } from "./pack";

export interface GardenScene {
  master: readonly [number, number];
  fps: number;
  light_step_seconds: number;
  drip_period_seconds: number;
  drip_rate_fade_fraction: number;
  mist_fade_fraction: number;
  mist_top: number;
  mist_band: readonly number[];
  noise_range: number;
  drips: readonly (readonly [number, number, number, number, number])[];
  wind: { frames: number; flow_step_px: number; gust: readonly number[] };
  water: {
    gravity_px: number;
    ring_speed: number;
    ring_life: number;
    ring_push: number;
    ring_light: number;
    calm_shimmer: number;
    gust_gain: number;
    gust_speed: number;
    gust_sparkle: number;
    mist_alpha: number;
    mist_speed: number;
    mist_colour: readonly [number, number, number];
  };
  ducks: {
    arrival_frames: number;
    settle_frames: number;
    sleep_frames: number;
  };
}

export type GardenPhase = "waiting" | "arrival" | "resting";
export type DuckClip = "event" | "settle" | "sleep";

export const WAITING_BEFORE_LIGHT_SECONDS = 3;

export function smoothstep(x: number): number {
  const c = Math.min(Math.max(x, 0), 1);
  return c * c * (3 - 2 * c);
}

export function lightWeight(
  scene: GardenScene,
  seconds: number,
  light: number | null,
): number {
  return light === null
    ? 0
    : smoothstep((seconds - light) / scene.light_step_seconds);
}

export function mistAlpha(
  scene: GardenScene,
  seconds: number,
  light: number | null,
): number {
  const alpha = scene.water.mist_alpha;
  if (light === null) return alpha;
  return (
    alpha *
    (1 -
      smoothstep(
        (seconds - light) /
          (scene.mist_fade_fraction * scene.light_step_seconds),
      ))
  );
}

export function arrivalFrame(scene: GardenScene, light: number): number {
  return Math.ceil((light + scene.light_step_seconds) * scene.fps - 1e-9);
}

export function duckClip(
  scene: GardenScene,
  duckFrame: number,
): { clip: DuckClip; image: number } | null {
  if (duckFrame < 0) return null;
  const { arrival_frames, settle_frames, sleep_frames } = scene.ducks;
  if (duckFrame < arrival_frames) return { clip: "event", image: duckFrame };
  const settle = duckFrame - arrival_frames;
  if (settle < settle_frames) return { clip: "settle", image: settle };
  return { clip: "sleep", image: (settle - settle_frames) % sleep_frames };
}

export function eventFrames(scene: GardenScene): number {
  return scene.ducks.arrival_frames + scene.ducks.settle_frames;
}

export function gardenPhase(
  scene: GardenScene,
  duckFrame: number,
): GardenPhase {
  if (duckFrame < 0) return "waiting";
  return duckFrame < eventFrames(scene) ? "arrival" : "resting";
}

export interface Ring {
  x: number;
  surface: number;
  radius: number;
  fade: number;
}

export interface Drop {
  x: number;
  y: number;
  speed: number;
}

export function dripsAt(
  scene: GardenScene,
  seconds: number,
  light: number | null,
): { rings: Ring[]; drops: Drop[] } {
  const water = scene.water;
  const period = scene.drip_period_seconds;
  const fadeSeconds = scene.drip_rate_fade_fraction * scene.light_step_seconds;
  const rings: Ring[] = [];
  const drops: Drop[] = [];
  const cycle = Math.floor(seconds / period);
  for (const k of [cycle - 1, cycle]) {
    for (const [start, x, top, surface, chance] of scene.drips) {
      const begin = start + k * period;
      if (begin < 0) continue;
      const rate =
        light === null ? 1 : 1 - smoothstep((begin - light) / fadeSeconds);
      const fall = Math.sqrt((2 * (surface - top)) / water.gravity_px);
      const age = seconds - begin;
      if (age < 0 || age > fall + water.ring_life || chance > rate) continue;
      if (age < fall) {
        drops.push({
          x,
          y: top + 0.5 * water.gravity_px * age * age,
          speed: water.gravity_px * age,
        });
        continue;
      }
      const tau = age - fall;
      rings.push({
        x,
        surface,
        radius: water.ring_speed * tau,
        fade: (1 - tau / water.ring_life) ** 2,
      });
    }
  }
  return { rings, drops };
}

export interface DuckRing {
  x: number;
  y: number;
  a: number;
  b: number;
  strength: number;
}

export function ringAspect(y: number): number {
  return 0.26 + 0.2 * Math.min(Math.max((y - 540) / 360, 0), 1);
}

function liveRing(
  ring: DuckWater["ring"],
  birth: DuckRingBirth,
  tau: number,
): DuckRing | null {
  if (tau < 0 || tau > ring.life) return null;
  const grow = ring.speed * tau;
  return {
    x: birth.x,
    y: birth.y,
    a: birth.half + grow,
    b: ringAspect(birth.y) * (birth.depth + grow),
    strength:
      birth.amp *
      (0.38 + 0.62 * smoothstep(tau / ring.rise)) *
      (1 - tau / ring.life) ** 1.5,
  };
}

export function duckRingsAt(
  scene: GardenScene,
  water: DuckWater,
  duckFrame: number,
): DuckRing[] {
  if (duckFrame < 0) return [];
  const { ring } = water;
  const seconds = duckFrame / scene.fps;
  const sleepSeconds = (duckFrame - eventFrames(scene)) / scene.fps;
  const live: DuckRing[] = [];
  for (const { arrival, sleep, sleep_period } of Object.values(water.rings)) {
    for (const birth of arrival) {
      const found = liveRing(ring, birth, seconds - birth.t);
      if (found) live.push(found);
    }
    if (sleepSeconds < 0) continue;
    for (const birth of sleep) {
      const last = Math.floor((sleepSeconds - birth.t) / sleep_period);
      const first = Math.max(
        0,
        Math.ceil((sleepSeconds - birth.t - ring.life) / sleep_period),
      );
      for (let j = first; j <= last; j += 1) {
        const found = liveRing(
          ring,
          birth,
          sleepSeconds - (birth.t + j * sleep_period),
        );
        if (found) live.push(found);
      }
    }
  }
  return live;
}

export interface GardenFrame {
  frame: number;
  seconds: number;
  light: number | null;
  duckFrame: number;
  phase: GardenPhase;
}

export class GardenClock {
  seconds = 0;
  light: number | null = null;
  private arrival = 0;
  private stalled = 0;
  private shownDuck = -1;

  constructor(private readonly scene: GardenScene) {}

  get frame(): number {
    return Math.floor(this.seconds * this.scene.fps + 1e-9);
  }

  rest(): void {
    const n = this.frame;
    this.arrival = n - eventFrames(this.scene);
    this.light = this.arrival / this.scene.fps - this.scene.light_step_seconds;
    this.stalled = 0;
    this.shownDuck = eventFrames(this.scene);
  }

  startEvent(): void {
    this.light = this.seconds + WAITING_BEFORE_LIGHT_SECONDS;
    this.arrival = arrivalFrame(this.scene, this.light);
    this.stalled = 0;
    this.shownDuck = -1;
  }

  wait(): void {
    this.light = null;
    this.stalled = 0;
    this.shownDuck = -1;
  }

  duckFrame(frame = this.frame): number {
    if (this.light === null) return -1;
    return frame - this.arrival - this.stalled;
  }

  advance(step: number, ready: (duckFrame: number) => boolean): GardenFrame {
    this.seconds += step;
    const wanted = this.duckFrame();
    if (wanted >= 0 && !ready(wanted)) {
      const held = Math.max(this.shownDuck, 0);
      if (held < wanted) this.stalled += wanted - held;
    }
    return this.at();
  }

  clone(): GardenClock {
    return Object.assign(new GardenClock(this.scene), this);
  }

  shown(duckFrame: number): void {
    if (duckFrame > this.shownDuck) this.shownDuck = duckFrame;
  }

  at(): GardenFrame {
    const duckFrame = this.duckFrame();
    return {
      frame: this.frame,
      seconds: this.seconds,
      light: this.light,
      duckFrame,
      phase:
        this.light === null ? "waiting" : gardenPhase(this.scene, duckFrame),
    };
  }
}

const DIGIT_ADVANCE = 208 / 3 / 144;

export function stoneDigitSize(
  text: string,
  size: number,
  maxWidth: number,
): number {
  return Math.min(size, maxWidth / (Math.max(1, text.length) * DIGIT_ADVANCE));
}
