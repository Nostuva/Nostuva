import type { PondDay } from "./pondScene.svelte";
import {
  hashString,
  lotusBaseRadius,
  MAX_CRIMSON_FLOWERS,
  placePond,
  pondBucket,
  seededRandom,
  spotOf,
  type LotusSpot,
  type NormalizedRect,
  type PondArea,
  type PondLayout,
} from "./lotusLayout";
import {
  lotusPose,
  waveHeight,
  type LotusPose,
  type WaveSample,
} from "./pondWaves";
import {
  CRIMSON_PALETTE,
  EMBER_PALETTE,
  hslToRgb,
  mergeKind,
  tierCount,
  type MergeKind,
  type TierCounts,
  type TierPalette,
} from "./lotusTiers";
import { tapBreakdown, type LotusTier } from "../../utils/counterDays";

interface Rgb {
  r: number;
  g: number;
  b: number;
}

interface Light {
  x: number;
  y: number;
  baseSize: number;
  brightness: number;
  phase: number;
  driftX: number;
  driftY: number;
  driftSpeedX: number;
  driftSpeedY: number;
  twinkleSpeed: number;
}

interface Ripple {
  x: number;
  y: number;
  startedAt: number;
  reach: number;
  strength: number;
}

interface Flower {
  tier: LotusTier;
  index: number;
  progress: number;
  direction: 1 | -1;
  updatedAt: number;
  span: number;
  home: LotusSpot;
  pinned: boolean;
  link: LotusSpot | null;
  slideFrom: LotusSpot | null;
  slideAt: number;
}

interface Shimmer {
  x: number;
  y: number;
  length: number;
  phase: number;
  speed: number;
}

interface PetalSpec {
  angle: number;
  length: number;
}

interface TierLook {
  palette: TierPalette | null;
  haloSize: number;
  haloAlpha: number;
  rings: number;
}

const RIPPLE_MS = 2800;
const RIPPLE_RINGS = 3;
const RIPPLE_STAGGER_MS = 190;
const MAX_RIPPLES = 30;
const WATER_SQUASH = 0.4;
const BLOOM_MS = 1800;
const CLOSE_MS = 700;
const MERGE_MS = 300;
const SLIDE_MS = 300;
const BREATH_MS = 5200;
const PUSH_TAIL_MS = 1600;
const PUSH_DECAY_MS = 460;
const PUSH_PERIOD_MS = 980;
const MAX_LIGHTS = 60;
const SHIMMER_COUNT = 38;
const DEG = Math.PI / 180;

const BACK_PETALS: PetalSpec[] = [
  { angle: -64, length: 0.92 },
  { angle: -32, length: 1.02 },
  { angle: 0, length: 1.12 },
  { angle: 32, length: 1.02 },
  { angle: 64, length: 0.92 },
];

const FRONT_PETALS: PetalSpec[] = [
  { angle: -48, length: 0.78 },
  { angle: -16, length: 0.88 },
  { angle: 16, length: 0.88 },
  { angle: 48, length: 0.78 },
];

const INNER_PETALS: PetalSpec[] = [
  { angle: -58, length: 0.5 },
  { angle: -30, length: 0.62 },
  { angle: 0, length: 0.7 },
  { angle: 30, length: 0.62 },
  { angle: 58, length: 0.5 },
];

const CORE_PETALS: PetalSpec[] = [
  { angle: -36, length: 0.34 },
  { angle: -12, length: 0.44 },
  { angle: 12, length: 0.44 },
  { angle: 36, length: 0.34 },
];

const TIER_LOOK: Record<LotusTier, TierLook> = {
  1: { palette: null, haloSize: 4.2, haloAlpha: 0.5, rings: 1 },
  2: { palette: EMBER_PALETTE, haloSize: 4.8, haloAlpha: 0.58, rings: 2 },
  3: { palette: CRIMSON_PALETTE, haloSize: 5.2, haloAlpha: 0.55, rings: 3 },
};

function paletteRgb(color: { h: number; s: number; l: number }): Rgb {
  const [r, g, b] = hslToRgb(color);
  return { r, g, b };
}

function parseHex(hex: string): Rgb {
  const value = hex.replace("#", "");
  const full =
    value.length === 3
      ? value
          .split("")
          .map(char => char + char)
          .join("")
      : value;
  const parsed = Number.parseInt(full.slice(0, 6), 16);
  if (Number.isNaN(parsed)) return { r: 245, g: 158, b: 11 };
  return { r: (parsed >> 16) & 255, g: (parsed >> 8) & 255, b: parsed & 255 };
}

function mixRgb(a: Rgb, b: Rgb, amount: number): Rgb {
  return {
    r: a.r + (b.r - a.r) * amount,
    g: a.g + (b.g - a.g) * amount,
    b: a.b + (b.b - a.b) * amount,
  };
}

function rgba(color: Rgb, alpha: number): string {
  return `rgba(${Math.round(color.r)},${Math.round(color.g)},${Math.round(color.b)},${alpha})`;
}

function easeOutCubic(t: number): number {
  return 1 - (1 - t) ** 3;
}

function lerp(from: number, to: number, amount: number): number {
  return from + (to - from) * amount;
}

const WHITE: Rgb = { r: 255, g: 244, b: 226 };

export class LotusPondRenderer {
  private readonly context: CanvasRenderingContext2D;
  private width = 0;
  private height = 0;
  private pixelRatio = 1;
  private glow: Rgb = parseHex("#f59e0b");
  private sprites = new Map<LotusTier, HTMLCanvasElement>();
  private lights: Light[] = [];
  private flowers: Flower[] = [];
  private counts: TierCounts = { crimson: 0, ember: 0, lotus: 0 };
  private ripples: Ripple[] = [];
  private shimmers: Shimmer[] = [];
  private sceneKey: string | null = null;
  private memoryId = "";
  private day = "";
  private layout: PondLayout | null = null;
  private keepOut: NormalizedRect[] = [];
  private keepOutSignature = "";
  private landscape = false;
  private reducedMotion = false;
  private readonly waveScratch: WaveSample = {
    height: 0,
    slopeX: 0,
    slopeY: 0,
  };
  private readonly pose: LotusPose = { dx: 0, dy: 0, rotation: 0, scale: 1 };
  private lightSignature = "";

  constructor(private readonly canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d");
    if (!context) throw new Error("2D canvas is unavailable");
    this.context = context;
    this.buildShimmers();
  }

  resize(width: number, height: number, pixelRatio: number) {
    const landscape = width > height;
    if (landscape !== this.landscape) this.layout = null;
    this.landscape = landscape;
    this.width = width;
    this.height = height;
    this.pixelRatio = pixelRatio;
    this.canvas.width = Math.round(width * pixelRatio);
    this.canvas.height = Math.round(height * pixelRatio);
  }

  setKeepOut(rects: NormalizedRect[]) {
    const signature = rects
      .map(rect => `${rect.left},${rect.top},${rect.right},${rect.bottom}`)
      .join("|");
    if (signature !== this.keepOutSignature) this.layout = null;
    this.keepOutSignature = signature;
    this.keepOut = rects;
  }

  setReducedMotion(reduced: boolean) {
    this.reducedMotion = reduced;
  }

  layoutSnapshot() {
    this.ensureLayout();
    const base = lotusBaseRadius(this.width, this.height);
    return this.flowers
      .filter(flower => flower.direction === 1)
      .map(flower => {
        const spot = this.spotFor(flower);
        return {
          tier: flower.tier,
          index: flower.index,
          x: Number(spot.x.toFixed(4)),
          y: Number(spot.y.toFixed(4)),
          radius: Number((base * spot.scale).toFixed(2)),
        };
      });
  }

  private area(): PondArea {
    return {
      width: this.width,
      height: this.height,
      keepOut: this.keepOut,
    };
  }

  private ensureLayout() {
    if (!this.width || !this.height) return;
    const bucket = pondBucket(this.counts.crimson);
    const needsCrimson = this.counts.crimson;
    if (
      this.layout &&
      this.layout.bucket === bucket &&
      this.layout.crimson.length >= needsCrimson
    ) {
      return;
    }
    this.layout = placePond(
      this.memoryId,
      this.day,
      needsCrimson,
      this.area(),
      this.layout,
    );
  }

  private spotFor(flower: Flower): LotusSpot {
    if (flower.pinned) return flower.home;
    this.ensureLayout();
    const spot = this.layout
      ? spotOf(this.layout, flower.tier, flower.index)
      : undefined;
    if (spot) flower.home = spot;
    return flower.home;
  }

  setGlow(hex: string) {
    this.glow = parseHex(hex);
    this.sprites.clear();
  }

  private newFlower(
    tier: LotusTier,
    index: number,
    progress: number,
    now: number,
  ): Flower {
    return {
      tier,
      index,
      progress,
      direction: 1,
      updatedAt: now,
      span: BLOOM_MS,
      home: { x: 0.5, y: 0.8, scale: 1, phases: [0, 0, 0, 0, 0, 0], tier },
      pinned: false,
      link: null,
      slideFrom: null,
      slideAt: 0,
    };
  }

  private targetCounts(todayCount: number): TierCounts {
    const parts = tapBreakdown(todayCount);
    return {
      crimson: Math.min(parts.crimson, MAX_CRIMSON_FLOWERS),
      ember: parts.ember,
      lotus: parts.lotus,
    };
  }

  setScene(
    key: string | null,
    day: string,
    todayCount: number,
    days: PondDay[],
    now: number,
  ): MergeKind {
    const sceneKey = `${key}|${day}`;
    const isNewScene = sceneKey !== this.sceneKey;
    this.sceneKey = sceneKey;
    this.memoryId = key ?? "";
    this.day = day;
    if (isNewScene) this.layout = null;
    this.syncLights(days);

    const target = this.targetCounts(todayCount);
    const kind = isNewScene ? null : mergeKind(this.counts, target);
    if (isNewScene || this.reducedMotion) {
      this.ripples = [];
      this.counts = target;
      this.layout = isNewScene ? null : this.layout;
      this.flowers = [];
      for (const tier of [3, 2, 1] as const) {
        for (let index = 0; index < tierCount(target, tier); index++) {
          this.flowers.push(this.newFlower(tier, index, 1, now));
        }
      }
      return kind;
    }
    this.transition(target, now);
    return kind;
  }

  private transition(target: TierCounts, now: number) {
    const shifting = pondBucket(target.crimson) !== (this.layout?.bucket ?? 0);
    const oldSpots = new Map<Flower, LotusSpot>();
    if (shifting) {
      for (const flower of this.flowers) {
        oldSpots.set(flower, this.spotFor(flower));
      }
      this.layout = null;
    }
    this.counts = target;

    const added: Flower[] = [];
    const removed: Flower[] = [];
    for (const tier of [3, 2, 1] as const) {
      const wanted = tierCount(target, tier);
      const ofTier = this.flowers.filter(flower => flower.tier === tier);
      for (let index = 0; index < wanted; index++) {
        const existing = ofTier.find(flower => flower.index === index);
        if (!existing) {
          const fresh = this.newFlower(tier, index, 0, now);
          this.flowers.push(fresh);
          added.push(fresh);
        } else if (existing.direction === -1) {
          existing.direction = 1;
          existing.pinned = false;
          existing.updatedAt = now;
          existing.span = existing.link ? MERGE_MS : BLOOM_MS;
          added.push(existing);
        }
      }
      for (const flower of ofTier) {
        if (flower.index < wanted || flower.direction === -1) continue;
        flower.direction = -1;
        flower.updatedAt = now;
        flower.span = CLOSE_MS;
        removed.push(flower);
      }
    }

    for (const [flower, spot] of oldSpots) {
      flower.home = spot;
      if (flower.direction === -1) {
        flower.pinned = true;
        continue;
      }
      flower.pinned = false;
      flower.slideFrom = spot;
      flower.slideAt = now;
    }

    const highest = (list: Flower[]) =>
      list.reduce<Flower | null>(
        (top, flower) => (!top || flower.tier >= top.tier ? flower : top),
        null,
      );
    const topAdded = highest(added);
    const topRemoved = highest(removed);

    const gathering = topAdded
      ? removed.filter(flower => flower.tier < topAdded.tier)
      : [];
    if (topAdded && gathering.length > 0) {
      const meeting = this.spotFor(topAdded);
      for (const flower of gathering) {
        flower.link = meeting;
        flower.span = MERGE_MS;
      }
      topAdded.span = MERGE_MS;
      const crimson = topAdded.tier === 3;
      this.addRipple(
        ...this.originOf(meeting),
        now,
        crimson ? 0.55 : 0.4,
        crimson ? 1 : 0.85,
      );
      return;
    }

    const scattering = topRemoved
      ? added.filter(flower => flower.tier < topRemoved.tier)
      : [];
    if (topRemoved && scattering.length > 0) {
      const origin = this.spotFor(topRemoved);
      for (const flower of scattering) {
        flower.link = origin;
        flower.span = MERGE_MS;
      }
      topRemoved.span = MERGE_MS;
      return;
    }

    for (const flower of added) {
      if (flower.progress > 0) continue;
      this.addRipple(...this.originOf(this.spotFor(flower)), now, 0.32, 0.9);
    }
  }

  private originOf(spot: LotusSpot): [number, number] {
    return [spot.x * this.width, spot.y * this.height];
  }

  addRipple(x: number, y: number, now: number, reach = 1, strength = 1) {
    for (let ring = 0; ring < RIPPLE_RINGS; ring++) {
      this.ripples.push({
        x,
        y,
        startedAt: now + ring * RIPPLE_STAGGER_MS,
        reach,
        strength: strength * (1 - ring * 0.28),
      });
    }
    if (this.ripples.length > MAX_RIPPLES) {
      this.ripples.splice(0, this.ripples.length - MAX_RIPPLES);
    }
  }

  isAnimating(now: number): boolean {
    if (
      this.ripples.some(
        ripple => now - ripple.startedAt < RIPPLE_MS + PUSH_TAIL_MS,
      )
    ) {
      return true;
    }
    return this.flowers.some(flower => {
      const settled = flower.direction === 1 ? 1 : 0;
      return flower.progress !== settled || flower.slideFrom !== null;
    });
  }

  draw(now: number) {
    const ctx = this.context;
    this.advanceFlowers(now);
    this.ripples = this.ripples.filter(
      ripple => now - ripple.startedAt < RIPPLE_MS + PUSH_TAIL_MS,
    );

    ctx.setTransform(this.pixelRatio, 0, 0, this.pixelRatio, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);
    ctx.globalCompositeOperation = "lighter";
    this.drawShimmers(now);
    this.drawLights(now);
    this.drawRipples(now);
    ctx.globalCompositeOperation = "source-over";
    const ordered = this.flowers
      .map(flower => ({ flower, y: this.spotFor(flower).y }))
      .sort((a, b) => a.y - b.y);
    for (const { flower } of ordered) this.drawFlower(flower, now);
  }

  private paletteOf(tier: LotusTier): {
    stroke: Rgb;
    fill: Rgb;
    halo: Rgb;
    core: Rgb;
  } {
    const palette = TIER_LOOK[tier].palette;
    if (!palette) {
      return {
        stroke: mixRgb(this.glow, WHITE, 0.42),
        fill: mixRgb(this.glow, WHITE, 0.12),
        halo: this.glow,
        core: WHITE,
      };
    }
    return {
      stroke: paletteRgb(palette.stroke),
      fill: paletteRgb(palette.fill),
      halo: paletteRgb(palette.halo),
      core: paletteRgb(palette.core),
    };
  }

  private getSprite(tier: LotusTier): HTMLCanvasElement {
    const cached = this.sprites.get(tier);
    if (cached) return cached;
    const size = 128;
    const sprite = document.createElement("canvas");
    sprite.width = size;
    sprite.height = size;
    const ctx = sprite.getContext("2d");
    if (!ctx) throw new Error("2D canvas is unavailable");
    const half = size / 2;
    const palette = this.paletteOf(tier);
    const centre = tier === 1 ? WHITE : mixRgb(palette.halo, palette.core, 0.5);
    const mid = tier === 1 ? mixRgb(this.glow, WHITE, 0.45) : palette.halo;
    const gradient = ctx.createRadialGradient(half, half, 0, half, half, half);
    gradient.addColorStop(0, rgba(centre, 1));
    gradient.addColorStop(0.14, rgba(mid, 0.9));
    gradient.addColorStop(0.42, rgba(palette.halo, 0.28));
    gradient.addColorStop(1, rgba(palette.halo, 0));
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);
    this.sprites.set(tier, sprite);
    return sprite;
  }

  private buildShimmers() {
    const random = seededRandom(hashString("pond-shimmer"));
    this.shimmers = Array.from({ length: SHIMMER_COUNT }, () => ({
      x: random(),
      y: 0.16 + random() * 0.82,
      length: 18 + random() * 54,
      phase: random() * Math.PI * 2,
      speed: 0.0004 + random() * 0.0007,
    }));
  }

  private syncLights(days: PondDay[]) {
    const recent = days
      .filter(day => day.count > 0)
      .sort((a, b) => (a.date < b.date ? 1 : -1))
      .slice(0, MAX_LIGHTS);
    const signature = recent.map(day => `${day.date}:${day.count}`).join("|");
    if (signature === this.lightSignature) return;
    this.lightSignature = signature;

    this.lights = recent.map(day => {
      const random = seededRandom(hashString(day.date));
      const brightness = Math.min(1, 0.18 + day.count / 12);
      return {
        x: 0.04 + random() * 0.92,
        y: 0.1 + random() * 0.86,
        baseSize: 14 + brightness * 26,
        brightness,
        phase: random() * Math.PI * 2,
        driftX: 6 + random() * 14,
        driftY: 3 + random() * 7,
        driftSpeedX: 0.00004 + random() * 0.00007,
        driftSpeedY: 0.00005 + random() * 0.00008,
        twinkleSpeed: 0.0004 + random() * 0.0006,
      };
    });
  }

  private advanceFlowers(now: number) {
    for (const flower of this.flowers) {
      const elapsed = Math.max(0, now - flower.updatedAt);
      const step = elapsed / flower.span;
      flower.progress = Math.min(
        1,
        Math.max(0, flower.progress + step * flower.direction),
      );
      flower.updatedAt = now;
      if (
        flower.slideFrom &&
        (now - flower.slideAt >= SLIDE_MS || this.reducedMotion)
      ) {
        flower.slideFrom = null;
      }
      if (flower.progress >= 1 && flower.direction === 1) flower.link = null;
    }
    this.flowers = this.flowers.filter(
      flower => !(flower.direction === -1 && flower.progress <= 0),
    );
  }

  private drawShimmers(now: number) {
    const ctx = this.context;
    ctx.fillStyle = "rgb(150,190,225)";
    for (const shimmer of this.shimmers) {
      const anchorX = shimmer.x * this.width;
      const anchorY = shimmer.y * this.height;
      const swell = waveHeight(anchorX, anchorY, now);
      const glint = 0.5 + 0.5 * Math.sin(shimmer.phase + now * shimmer.speed);
      const pulse = (0.5 + 0.5 * swell) * (0.35 + 0.65 * glint);
      ctx.globalAlpha = 0.085 * pulse * pulse;
      const x = anchorX + Math.sin(now * shimmer.speed * 0.4) * 10 + swell * 9;
      ctx.fillRect(x - shimmer.length / 2, anchorY, shimmer.length, 1);
    }
    ctx.globalAlpha = 1;
  }

  private drawLights(now: number) {
    const ctx = this.context;
    const sprite = this.getSprite(1);
    for (const light of this.lights) {
      const x =
        light.x * this.width +
        Math.sin(light.phase + now * light.driftSpeedX) * light.driftX;
      const y =
        light.y * this.height +
        Math.cos(light.phase + now * light.driftSpeedY) * light.driftY;
      const twinkle =
        0.78 + 0.22 * Math.sin(light.phase * 3 + now * light.twinkleSpeed);
      const size = light.baseSize;
      ctx.globalAlpha = (0.05 + 0.26 * light.brightness) * twinkle;
      ctx.drawImage(sprite, x - size / 2, y - size * 0.3, size, size * 0.6);
    }
    ctx.globalAlpha = 1;
  }

  private rippleReach(): number {
    return Math.min(Math.max(this.width, this.height) * 0.9, 720);
  }

  private applyRipplePush(
    pose: LotusPose,
    x: number,
    y: number,
    radius: number,
    now: number,
  ) {
    const fullReach = this.rippleReach();
    for (const ripple of this.ripples) {
      const age = now - ripple.startedAt;
      if (age <= 0) continue;
      const dx = x - ripple.x;
      const dy = (y - ripple.y) / WATER_SQUASH;
      const distance = Math.hypot(dx, dy);
      if (distance < 2) continue;
      const progress = distance / (fullReach * ripple.reach);
      if (progress >= 1) continue;
      const arrival = RIPPLE_MS * (1 - (1 - progress) ** (1 / 3));
      const since = age - arrival;
      if (since <= 0 || since > PUSH_TAIL_MS) continue;
      const swing =
        Math.sin((since * Math.PI * 2) / PUSH_PERIOD_MS) *
        Math.exp(-since / PUSH_DECAY_MS);
      const push =
        radius * 0.55 * ripple.strength * (1 - progress) ** 1.2 * swing;
      const unitX = dx / distance;
      const unitY = dy / distance;
      pose.dx += unitX * push;
      pose.dy += unitY * push * WATER_SQUASH;
      pose.rotation += (unitX * push * 0.16) / radius;
    }
  }

  private drawRipples(now: number) {
    const ctx = this.context;
    const maxReach = this.rippleReach();
    const tint = rgba(mixRgb(this.glow, WHITE, 0.55), 1);
    ctx.strokeStyle = tint;
    for (const ripple of this.ripples) {
      const age = now - ripple.startedAt;
      if (age < 0) continue;
      const t = age / RIPPLE_MS;
      if (t >= 1) continue;
      const radius = easeOutCubic(t) * maxReach * ripple.reach + 4;
      ctx.globalAlpha = 0.3 * ripple.strength * (1 - t) ** 1.7;
      ctx.lineWidth = 1 + (1 - t) * 1.1;
      ctx.beginPath();
      ctx.ellipse(
        ripple.x,
        ripple.y,
        radius,
        radius * WATER_SQUASH,
        0,
        0,
        Math.PI * 2,
      );
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  }

  private placement(flower: Flower, now: number): LotusSpot {
    const spot = this.spotFor(flower);
    let { x, y, scale } = spot;
    if (flower.slideFrom) {
      const t = easeOutCubic(
        Math.min(1, Math.max(0, (now - flower.slideAt) / SLIDE_MS)),
      );
      x = lerp(flower.slideFrom.x, x, t);
      y = lerp(flower.slideFrom.y, y, t);
      scale = lerp(flower.slideFrom.scale, scale, t);
    }
    if (flower.link) {
      const gathered =
        flower.direction === -1
          ? easeOutCubic(1 - flower.progress)
          : 1 - easeOutCubic(flower.progress);
      x = lerp(x, flower.link.x, gathered);
      y = lerp(y, flower.link.y, gathered);
      scale = lerp(scale, flower.link.scale, gathered);
    }
    return { x, y, scale, phases: spot.phases, tier: flower.tier };
  }

  private drawFlower(flower: Flower, now: number) {
    const ctx = this.context;
    const linked = flower.link !== null;
    const eased = easeOutCubic(flower.progress);
    if ((linked ? flower.progress : eased) <= 0.01) return;
    const open = linked ? 1 : eased;
    const appear = linked
      ? Math.min(1, flower.progress * 2.5)
      : Math.min(1, eased * 3);
    const flash =
      !linked && flower.progress < 1 ? Math.sin(flower.progress * Math.PI) : 0;

    const placed = this.placement(flower, now);
    if (placed.scale <= 0) return;
    const x = placed.x * this.width;
    const y = placed.y * this.height;
    const radius = lotusBaseRadius(this.width, this.height) * placed.scale;
    const pose = lotusPose(
      x,
      y,
      radius,
      placed.phases,
      now,
      this.waveScratch,
      this.pose,
    );
    this.applyRipplePush(pose, x, y, radius, now);

    const look = TIER_LOOK[flower.tier];
    const palette = this.paletteOf(flower.tier);
    const sprite = this.getSprite(flower.tier);
    const crimson = flower.tier === 3;
    const breath =
      0.5 + 0.5 * Math.sin((now / BREATH_MS) * Math.PI * 2 + placed.phases[1]);

    ctx.save();
    ctx.translate(x + pose.dx, y + pose.dy);
    ctx.rotate(pose.rotation);
    ctx.scale(pose.scale, pose.scale);
    ctx.globalAlpha = appear;

    ctx.fillStyle = "rgba(7,24,24,0.92)";
    ctx.strokeStyle = "rgba(80,160,150,0.22)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.ellipse(
      0,
      radius * 0.06,
      radius * 1.75,
      radius * 0.4,
      0,
      0,
      Math.PI * 2,
    );
    ctx.fill();
    ctx.stroke();

    ctx.globalCompositeOperation = "lighter";
    if (crimson)
      this.drawWaterRing(radius, appear, now, placed.phases[2], palette.stroke);
    const haloSize = radius * (look.haloSize + flash * 2.2);
    ctx.globalAlpha = appear * (look.haloAlpha + flash * 0.4);
    ctx.drawImage(
      sprite,
      -haloSize / 2,
      -haloSize * 0.62,
      haloSize,
      haloSize * 0.9,
    );
    ctx.globalAlpha = appear * 0.35;
    ctx.drawImage(
      sprite,
      -radius * 1.8,
      radius * 0.1,
      radius * 3.6,
      radius * 1.1,
    );
    if (crimson) {
      const glowSize = radius * 2.3;
      ctx.globalAlpha = appear * (0.1 + 0.3 * breath);
      ctx.drawImage(
        sprite,
        -glowSize / 2,
        -radius * 0.9,
        glowSize,
        glowSize * 0.8,
      );
    }

    ctx.globalAlpha = appear;
    ctx.globalCompositeOperation =
      flower.tier === 1 ? "lighter" : "source-over";
    ctx.lineJoin = "round";
    ctx.lineWidth = Math.max(1, radius * 0.045);
    const fillBoost = (flower.tier - 1) * 0.09;
    this.drawPetals(BACK_PETALS, radius, open, 0.62, palette, fillBoost);
    this.drawPetals(FRONT_PETALS, radius, open, 1, palette, fillBoost);
    if (look.rings >= 2) {
      this.drawPetals(
        INNER_PETALS,
        radius,
        open,
        1,
        { stroke: palette.core, fill: palette.stroke },
        fillBoost + 0.1,
      );
    }
    if (look.rings >= 3) {
      this.drawPetals(
        CORE_PETALS,
        radius,
        open,
        1,
        { stroke: palette.core, fill: palette.core },
        fillBoost + 0.2,
      );
    }

    ctx.globalAlpha = appear * 0.32;
    ctx.strokeStyle = rgba(
      flower.tier === 1 ? mixRgb(this.glow, WHITE, 0.5) : palette.stroke,
      1,
    );
    ctx.beginPath();
    ctx.ellipse(
      0,
      radius * 0.04,
      radius * 1.15,
      radius * 0.2,
      0,
      0,
      Math.PI * 2,
    );
    ctx.stroke();
    ctx.restore();
  }

  private drawWaterRing(
    radius: number,
    appear: number,
    now: number,
    phase: number,
    stroke: Rgb,
  ) {
    const ctx = this.context;
    const cycle = (now / BREATH_MS + phase / (Math.PI * 2)) % 1;
    const ringRadius = radius * (1.95 + 0.55 * easeOutCubic(cycle));
    ctx.globalAlpha = appear * 0.34 * (1 - cycle) ** 1.4;
    ctx.strokeStyle = rgba(stroke, 1);
    ctx.lineWidth = Math.max(1, radius * 0.03);
    ctx.beginPath();
    ctx.ellipse(
      0,
      radius * 0.06,
      ringRadius,
      ringRadius * 0.4,
      0,
      0,
      Math.PI * 2,
    );
    ctx.stroke();
  }

  private drawPetals(
    petals: PetalSpec[],
    radius: number,
    open: number,
    intensity: number,
    palette: { stroke: Rgb; fill: Rgb },
    fillBoost: number,
  ) {
    const ctx = this.context;
    ctx.strokeStyle = rgba(palette.stroke, 0.9 * intensity);
    ctx.fillStyle = rgba(palette.fill, 0.16 * intensity + 0.03 + fillBoost);
    for (const petal of petals) {
      const angle = petal.angle * DEG * open;
      const length = radius * petal.length * (0.52 + 0.48 * open);
      const width = length * (0.3 - 0.06 * (1 - open));
      const dx = Math.sin(angle);
      const dy = -Math.cos(angle);
      const px = Math.cos(angle);
      const py = Math.sin(angle);
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.bezierCurveTo(
        dx * length * 0.3 - px * width,
        dy * length * 0.3 - py * width,
        dx * length * 0.78 - px * width * 0.8,
        dy * length * 0.78 - py * width * 0.8,
        dx * length,
        dy * length,
      );
      ctx.bezierCurveTo(
        dx * length * 0.78 + px * width * 0.8,
        dy * length * 0.78 + py * width * 0.8,
        dx * length * 0.3 + px * width,
        dy * length * 0.3 + py * width,
        0,
        0,
      );
      ctx.fill();
      ctx.stroke();
    }
  }
}
