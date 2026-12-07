import { clamp, focalFor, smoothstep } from "../Field/depth";
import type { Rect } from "../Field/types";
import { keptOutlines, nearestIndex, type Point } from "./density";
import { buildOutline, type Lane, type Outline } from "./plan";
import { between, hash32, randomSource, shuffled } from "./rng";
import { SHAPE_DECK, shapeOf, type ShapeKind } from "./shapes";
import type { GhostStyle } from "./style";
import { createZoneSprites, type GhostZone, type ZoneSprite } from "./zones";

export interface PaintState {
  light: number;
  entrance: number;
  still: boolean;
  density: number;
  gain: number;
}

export interface StageOptions {
  cells?: (width: number, height: number) => Rect[];
  outline?: (index: number, lap: number, random: () => number) => Outline;
  fit?: number;
  period?: (cells: number) => number | undefined;
}

export interface Stage {
  resize(width: number, height: number, ratio: number): void;
  setZones(zones: GhostZone[]): void;
  paint(ms: number, state: PaintState): void;
  claim(target: Rect): Point | null;
  clear(): void;
  outlineCount(): number;
  visibleCount(): number;
  drawingCount(): number;
}

interface Slot {
  index: number;
  box: Rect;
  period: number;
  offset: number;
  band: number;
  farness: number;
  drift: readonly [number, number, number, number];
  lap: number;
  built: Lap | null;
  presence: number;
  claimedAt: number | null;
  shown: boolean;
  centre: Point;
}

interface Lap {
  outline: Outline;
  anchorX: number;
  anchorY: number;
  z0: number;
  size: number;
  yaw: number;
  pitch: number;
  roll: number;
  trace: number;
  hold: number;
  fade: number;
  penScale: number;
}

interface View {
  cx: number;
  cy: number;
  focal: number;
  z: number;
  size: number;
  cosRoll: number;
  sinRoll: number;
  cosYaw: number;
  sinYaw: number;
  cosPitch: number;
  sinPitch: number;
}

const REFERENCE_AREA = 1_296_000;
const AREA_EXPONENT = 0.6;
const MAX_OUTLINES = 44;
const MAX_CELL_ASPECT = 1.3;
const MAX_ROWS = 10;
const MAX_COLUMNS = 12;
const SWAY_X = 0.24;
const SWAY_Y = 0.16;
const MAX_ALPHA = 0.95;
const STILL_ALPHA = 0.55;
const STILL_SKIP = 3;
const PEN_SPRITE_SIZE = 64;
const PEN_EASE = 0.5;
const DEGREES = Math.PI / 180;
const DECK_STEP = 5;
const THIN_MS = 700;
const MAX_SETTLE_MS = 250;
const CLAIM_MS = 1300;
const CLAIM_GAIN = 1.1;
const PREROLL_S = 0.4;
const TILT_MARGIN = 1.1;
const PEN_REFERENCE = 380;

let projectedX = 0;
let projectedY = 0;

function project(view: View, x: number, y: number) {
  const scaledX = x * view.size;
  const scaledY = y * view.size;
  const rolledX = scaledX * view.cosRoll - scaledY * view.sinRoll;
  const rolledY = scaledX * view.sinRoll + scaledY * view.cosRoll;
  const depth = view.z + rolledX * view.sinYaw + rolledY * view.sinPitch;
  const gain = view.focal / depth;
  projectedX = view.cx + rolledX * view.cosYaw * gain;
  projectedY = view.cy + rolledY * view.cosPitch * gain;
}

function traceRange(
  path: Path2D,
  outline: Outline,
  lane: Lane,
  from: number,
  to: number,
  view: View,
) {
  const { xy, cum, starts, ends } = outline;
  for (let contour = lane.first; contour < lane.last; contour++) {
    const first = starts[contour];
    const last = ends[contour] - 1;
    if (cum[first] >= to) break;
    if (cum[last] <= from) continue;
    let down = false;
    for (let index = first; index < last; index++) {
      const begin = cum[index];
      const end = cum[index + 1];
      if (end <= from || end === begin) continue;
      if (begin >= to) break;
      const span = end - begin;
      const enter = Math.max(0, (from - begin) / span);
      const leave = Math.min(1, (to - begin) / span);
      const x0 = xy[index * 2];
      const y0 = xy[index * 2 + 1];
      const dx = xy[index * 2 + 2] - x0;
      const dy = xy[index * 2 + 3] - y0;
      if (!down || enter > 0) {
        project(view, x0 + dx * enter, y0 + dy * enter);
        path.moveTo(projectedX, projectedY);
        down = true;
      }
      project(view, x0 + dx * leave, y0 + dy * leave);
      path.lineTo(projectedX, projectedY);
    }
  }
}

function cellGrid(count: number, width: number, height: number) {
  let best = { columns: 1, rows: Math.max(1, count) };
  let bestScore = Infinity;
  for (let rows = 1; rows <= MAX_ROWS; rows++) {
    for (let columns = 1; columns <= MAX_COLUMNS; columns++) {
      const cellAspect = width / columns / (height / rows);
      const squareness = Math.abs(Math.log(cellAspect));
      const score =
        Math.abs(columns * rows - count) + squareness * count * 0.25;
      if (score < bestScore) {
        bestScore = score;
        best = { columns, rows };
      }
    }
  }
  return best;
}

function slotTarget(style: GhostStyle, width: number, height: number) {
  const scaled = Math.round(
    style.count * Math.pow((width * height) / REFERENCE_AREA, AREA_EXPONENT),
  );
  return clamp(scaled, style.minCount, MAX_OUTLINES);
}

function penSprite(color: readonly [number, number, number]) {
  const canvas = document.createElement("canvas");
  canvas.width = PEN_SPRITE_SIZE;
  canvas.height = PEN_SPRITE_SIZE;
  const context = canvas.getContext("2d");
  if (!context) return canvas;
  const [red, green, blue] = color.map(value => Math.round((value + 255) / 2));
  const half = PEN_SPRITE_SIZE / 2;
  const gradient = context.createRadialGradient(
    half,
    half,
    0,
    half,
    half,
    half,
  );
  gradient.addColorStop(0, `rgb(${red} ${green} ${blue} / 1)`);
  gradient.addColorStop(0.16, `rgb(${red} ${green} ${blue} / 0.55)`);
  gradient.addColorStop(0.5, `rgb(${red} ${green} ${blue} / 0.1)`);
  gradient.addColorStop(1, `rgb(${red} ${green} ${blue} / 0)`);
  context.fillStyle = gradient;
  context.fillRect(0, 0, PEN_SPRITE_SIZE, PEN_SPRITE_SIZE);
  return canvas;
}

function penCurve(progress: number) {
  const eased = progress * progress * (3 - 2 * progress);
  return progress * (1 - PEN_EASE) + eased * PEN_EASE;
}

function approach(value: number, target: number, amount: number) {
  if (value < target) return Math.min(target, value + amount);
  return Math.max(target, value - amount);
}

export function createStage(
  canvas: HTMLCanvasElement,
  style: GhostStyle,
  seed: number,
  options: StageOptions = {},
): Stage {
  const context = canvas.getContext("2d");
  const pen = penSprite(style.color);
  const outlines = new Map<ShapeKind, Outline>();
  let width = 1;
  let height = 1;
  let ratio = 1;
  let focal = 900;
  let deck: ShapeKind[] = [];
  let slots: Slot[] = [];
  let sprites: ZoneSprite[] = [];
  let spriteFor = createZoneSprites(ratio);
  let zones: GhostZone[] = [];
  let visible = 0;
  let drawing = 0;
  let settledAt = -1;
  const [red, green, blue] = style.color;

  function outlineOf(kind: ShapeKind): Outline {
    let outline = outlines.get(kind);
    if (!outline) {
      outline = buildOutline(shapeOf(kind));
      outlines.set(kind, outline);
    }
    return outline;
  }

  function makeSlot(
    index: number,
    box: Rect,
    offset: number,
    fixedPeriod?: number,
  ): Slot {
    const own = randomSource(hash32(seed, index, 31));
    const drawnPeriod = between(own, style.period.min, style.period.max);
    const farness = (index * 0.6180339887 + 0.31) % 1;
    return {
      index,
      box,
      period: fixedPeriod ?? drawnPeriod,
      offset,
      band: style.band.min + (style.band.max - style.band.min) * farness,
      farness,
      drift: [
        (0.15 + own() * 0.35) * style.drift,
        (0.12 + own() * 0.3) * style.drift,
        0.04 + own() * 0.06,
        own() * Math.PI * 2,
      ],
      lap: -1,
      built: null,
      presence: 1,
      claimedAt: null,
      shown: false,
      centre: { x: box.x + box.w / 2, y: box.y + box.h / 2 },
    };
  }

  function arrangeCells(cells: Rect[]) {
    const fixedPeriod = options.period?.(cells.length);
    const lap = fixedPeriod ?? (style.period.min + style.period.max) / 2;
    const spacing = lap / cells.length;
    slots = cells.map((box, index) =>
      makeSlot(index, box, PREROLL_S + index * spacing, fixedPeriod),
    );
  }

  function arrangeGrid() {
    const grid = cellGrid(slotTarget(style, width, height), width, height);
    const cells = grid.columns * grid.rows;
    const cellWidth = width / grid.columns;
    const cellHeight = height / grid.rows;
    const random = randomSource(hash32(seed, 7));
    const assignment = shuffled(
      Array.from({ length: cells }, (_, cell) => cell),
      random,
    );
    const quadrantOf = (cell: number) => {
      const column = cell % grid.columns;
      const row = Math.floor(cell / grid.columns);
      return (
        (row + 0.5 >= grid.rows / 2 ? 2 : 0) +
        (column + 0.5 >= grid.columns / 2 ? 1 : 0)
      );
    };
    const members: number[][] = [[], [], [], []];
    assignment.forEach((cell, index) => members[quadrantOf(cell)].push(index));
    const turn = [random(), random(), random(), random()];
    const offsetOf = (index: number) => {
      const group = members[quadrantOf(assignment[index])];
      const place = group.indexOf(index);
      return (
        ((place + turn[quadrantOf(assignment[index])]) / group.length) *
        style.period.max
      );
    };
    slots = assignment.map((cell, index) =>
      makeSlot(
        index,
        {
          x: (cell % grid.columns) * cellWidth,
          y: Math.floor(cell / grid.columns) * cellHeight,
          w: cellWidth,
          h: cellHeight,
        },
        offsetOf(index),
      ),
    );
  }

  function arrange() {
    deck = shuffled(SHAPE_DECK, randomSource(hash32(seed, 11)));
    const cells = options.cells?.(width, height);
    if (cells) arrangeCells(cells);
    else arrangeGrid();
    settledAt = -1;
  }

  function buildLap(slot: Slot, lap: number): Lap {
    const random = randomSource(hash32(seed, slot.index, lap + 1000));
    const outline = options.outline
      ? options.outline(
          slot.index,
          lap,
          randomSource(hash32(seed, slot.index, lap + 5000)),
        )
      : outlineOf(deck[(slot.index + lap * DECK_STEP) % deck.length]);
    const { box } = slot;
    const fraction =
      style.width.max + (style.width.min - style.width.max) * slot.farness;
    const jitter = 0.88 + random() * 0.24;
    const limited = options.cells
      ? Math.min(box.w, box.h * outline.aspect) * (options.fit ?? 0.88) * jitter
      : Math.min(
          Math.sqrt(box.w * box.h) * fraction * jitter,
          box.h * MAX_CELL_ASPECT * outline.aspect,
        );
    const z0 = slot.band + (random() - 0.5) * 1.2;
    const trace = between(random, style.trace.min, style.trace.max);
    const hold = between(random, style.hold.min, style.hold.max);
    const fade = between(random, style.fade.min, style.fade.max);
    const room = Math.max(1, slot.period - 1.5);
    const total = trace + hold + fade;
    const shrink = total > room ? room / total : 1;
    const slackX = options.cells
      ? Math.max(0, box.w - limited * TILT_MARGIN) * 0.8
      : box.w * 0.6;
    const slackY = options.cells
      ? Math.max(0, box.h - (limited / outline.aspect) * TILT_MARGIN) * 0.8
      : box.h * 0.6;
    const anchorX = box.x + box.w / 2 + (random() - 0.5) * slackX;
    const anchorY = box.y + box.h / 2 + (random() - 0.5) * slackY;
    const tilt = () => (random() - 0.5) * 2 * DEGREES;
    return {
      outline,
      anchorX,
      anchorY,
      z0,
      size: ((limited / outline.aspect) * z0) / focal,
      yaw: tilt() * style.yaw,
      pitch: tilt() * style.pitch,
      roll: tilt() * style.roll,
      trace: trace * shrink,
      hold: hold * shrink,
      fade: fade * shrink,
      penScale: options.cells ? clamp(limited / PEN_REFERENCE, 0.85, 1.8) : 1,
    };
  }

  function lapOf(slot: Slot, lap: number): Lap {
    if (slot.lap !== lap || !slot.built) {
      slot.built = buildLap(slot, lap);
      slot.lap = lap;
    }
    return slot.built;
  }

  function resize(nextWidth: number, nextHeight: number, nextRatio: number) {
    width = Math.max(1, nextWidth);
    height = Math.max(1, nextHeight);
    ratio = nextRatio;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    focal = focalFor({ x: 0, y: 0, w: width, h: height });
    spriteFor = createZoneSprites(ratio);
    arrange();
    sprites = zones.map(spriteFor);
  }

  function setZones(next: GhostZone[]) {
    zones = next;
    sprites = zones.map(spriteFor);
  }

  function settle(ms: number, state: PaintState) {
    const primed = settledAt >= 0 && !state.still;
    const step = primed ? clamp(ms - settledAt, 0, MAX_SETTLE_MS) : Infinity;
    settledAt = ms;
    const keep = keptOutlines(slots.length, state.density);
    let rank = 0;
    for (const slot of slots) {
      if (slot.claimedAt !== null) continue;
      const wanted = rank < keep ? 1 : 0;
      rank += 1;
      slot.presence = Number.isFinite(step)
        ? approach(slot.presence, wanted, step / THIN_MS)
        : wanted;
    }
  }

  function lifeOf(lap: Lap, local: number, state: PaintState) {
    if (state.still) return { reveal: 1, life: STILL_ALPHA, tracing: 0 };
    const lit = state.light;
    const { trace, hold, fade } = lap;
    let reveal = 1;
    let life = 0;
    let tracing = 0;
    if (local < trace) {
      const progress = local / trace;
      reveal = penCurve(progress);
      life = smoothstep(0, 0.8, local);
      tracing =
        smoothstep(0, 0.03, progress) * (1 - smoothstep(0.97, 1, progress));
    } else if (local < trace + hold) {
      life = 1;
    } else if (local < trace + hold + fade) {
      const progress = (local - trace - hold) / fade;
      life = 1 - smoothstep(0, 1, progress);
    } else {
      reveal = 0;
    }
    if (lit > 0) {
      reveal = reveal + (1 - reveal) * lit;
      life = Math.max(life, lit * 0.55);
      tracing *= 1 - lit;
    }
    return { reveal, life, tracing };
  }

  function claimFlourish(slot: Slot, ms: number) {
    const progress = clamp((ms - (slot.claimedAt ?? ms)) / CLAIM_MS);
    return {
      progress,
      weight: 1 - smoothstep(0.3, 1, progress),
      boost:
        1 +
        CLAIM_GAIN *
          smoothstep(0, 0.15, progress) *
          (1 - smoothstep(0.15, 0.55, progress)),
    };
  }

  function drawOutline(
    slot: Slot,
    lap: Lap,
    local: number,
    ms: number,
    state: PaintState,
  ) {
    if (!context) return;
    const claimed = slot.claimedAt !== null;
    const flourish = claimed ? claimFlourish(slot, ms) : null;
    if (flourish && flourish.progress >= 1) return;
    const weight = flourish ? flourish.weight : smoothstep(0, 1, slot.presence);
    const lived = lifeOf(lap, local, state);
    const reveal = flourish
      ? Math.max(lived.reveal, smoothstep(0, 0.3, flourish.progress))
      : lived.reveal;
    const life = flourish ? Math.max(lived.life, 1) : lived.life;
    const tracing = flourish ? 0 : lived.tracing;
    slot.shown = false;
    if (weight <= 0.002 || life <= 0.002 || reveal <= 0) return;
    const seconds = ms / 1000;
    const z = state.still
      ? lap.z0 * (1 - style.approach * 0.4)
      : lap.z0 * (1 - style.approach * (local / slot.period));
    const radial = lap.z0 / z;
    const gain = focal / z;
    const swayX = state.still
      ? 0
      : SWAY_X * style.sway * Math.sin(seconds * 0.19 + 1);
    const swayY = state.still
      ? 0
      : SWAY_Y * style.sway * Math.sin(seconds * 0.23 + 2);
    const driftX = state.still
      ? 0
      : slot.drift[0] * Math.sin(seconds * slot.drift[2] + slot.drift[3]);
    const driftY = state.still
      ? 0
      : slot.drift[1] *
        Math.sin(seconds * slot.drift[2] * 1.3 + slot.drift[3] + 1.7);
    const centreX = width / 2;
    const centreY = height / 2;
    const view: View = {
      cx: centreX + (lap.anchorX - centreX) * radial + (driftX - swayX) * gain,
      cy: centreY + (lap.anchorY - centreY) * radial + (driftY - swayY) * gain,
      focal,
      z,
      size: lap.size,
      cosRoll: Math.cos(lap.roll),
      sinRoll: Math.sin(lap.roll),
      cosYaw: Math.cos(lap.yaw),
      sinYaw: Math.sin(lap.yaw),
      cosPitch: Math.cos(lap.pitch),
      sinPitch: Math.sin(lap.pitch),
    };
    slot.centre.x = view.cx;
    slot.centre.y = view.cy;
    const nearness = clamp(1 - (z - 3) / 14);
    const depthAlpha =
      smoothstep(1.4, 3.6, z) * Math.exp(-style.fog * Math.max(z - 3, 0));
    const boost =
      (1 + state.light * (style.litGain - 1)) * (flourish?.boost ?? 1);
    const strength =
      depthAlpha * state.entrance * Math.min(life, 1.2) * weight * state.gain;
    const alpha = Math.min(MAX_ALPHA, style.peak * strength * boost);
    if (alpha <= 0.003) return;
    slot.shown = true;
    visible += 1;
    if (tracing > 0.01) drawing += 1;

    const lineWidth =
      style.lineWidth * (0.8 + 0.5 * nearness) * Math.sqrt(lap.penScale);
    const { lanes } = lap.outline;
    const path = new Path2D();
    const pens: Array<[number, number]> = [];
    for (const lane of lanes) {
      traceRange(path, lap.outline, lane, 0, reveal * lane.total, view);
      pens.push([projectedX, projectedY]);
    }

    context.lineCap = "round";
    context.lineJoin = "round";
    context.lineWidth = lineWidth;
    context.strokeStyle = `rgb(${red} ${green} ${blue} / ${alpha})`;
    context.stroke(path);

    if (tracing > 0.01) {
      const tail = new Path2D();
      for (const lane of lanes) {
        const revealed = reveal * lane.total;
        traceRange(
          tail,
          lap.outline,
          lane,
          Math.max(0, revealed - lane.total * style.tail),
          revealed,
          view,
        );
      }
      const hot = Math.min(MAX_ALPHA, style.hot * strength * tracing);
      context.lineWidth = lineWidth * 1.35;
      context.strokeStyle = `rgb(${red} ${green} ${blue} / ${hot})`;
      context.stroke(tail);
      const radius = style.penRadius * (0.7 + 0.5 * nearness) * lap.penScale;
      context.globalAlpha = Math.min(1, style.penGlow * strength * tracing);
      for (const [penX, penY] of pens) {
        context.drawImage(
          pen,
          penX - radius,
          penY - radius,
          radius * 2,
          radius * 2,
        );
      }
      context.globalAlpha = 1;
    }
  }

  function paint(ms: number, state: PaintState) {
    if (!context) return;
    settle(ms, state);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.globalCompositeOperation = "source-over";
    context.clearRect(0, 0, width, height);
    visible = 0;
    drawing = 0;
    const seconds = ms / 1000;
    const ordered = slots
      .map(slot => {
        const clock = seconds + slot.offset;
        const lap = Math.floor(clock / slot.period);
        const local = clock - lap * slot.period;
        return { slot, lap: lapOf(slot, lap), local };
      })
      .sort((a, b) => b.lap.z0 - a.lap.z0);
    for (const entry of ordered) {
      const { slot } = entry;
      if (state.still && slot.claimedAt !== null) continue;
      if (state.still && slot.index % STILL_SKIP === STILL_SKIP - 1) continue;
      const local = state.still
        ? entry.lap.trace + entry.lap.hold * 0.5
        : entry.local;
      drawOutline(slot, entry.lap, local, ms, state);
    }
    context.globalCompositeOperation = "destination-out";
    for (const sprite of sprites) {
      context.drawImage(
        sprite.canvas,
        sprite.x,
        sprite.y,
        sprite.width,
        sprite.height,
      );
    }
    context.globalCompositeOperation = "source-over";
  }

  function claim(target: Rect): Point | null {
    const free = slots.filter(
      slot => slot.claimedAt === null && slot.presence > 0.5,
    );
    const lit = free.filter(slot => slot.shown);
    const pool = lit.length > 0 ? lit : free;
    const aim = { x: target.x + target.w / 2, y: target.y + target.h / 2 };
    const index = nearestIndex(
      pool.map(slot => slot.centre),
      aim,
    );
    if (index < 0) return null;
    const slot = pool[index];
    slot.claimedAt = Math.max(settledAt, 0);
    return { x: slot.centre.x, y: slot.centre.y };
  }

  function clear() {
    context?.setTransform(ratio, 0, 0, ratio, 0, 0);
    context?.clearRect(0, 0, width, height);
  }

  return {
    resize,
    setZones,
    paint,
    claim,
    clear,
    outlineCount: () => slots.length,
    visibleCount: () => visible,
    drawingCount: () => drawing,
  };
}
