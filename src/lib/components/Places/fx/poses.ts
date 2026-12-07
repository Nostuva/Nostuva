import { clusterSpot } from "../../Field/compositions";
import type {
  Ctx,
  FieldItem,
  Home,
  Pose,
  PoseFn,
  Rect,
} from "$lib/components/Field/types";
import type { PlaceId } from "$lib/settings/places";
import { MINE_ID, THEIRS_ID } from "./conflictIds";
import type { ConflictView } from "./conflictPair.svelte";
import {
  depthOf,
  layoutTrashAxis,
  LIFE_DAYS,
  type AxisSlot,
  type TrashEntry,
} from "./trashAxis";
import type { StoredReads } from "./reads.svelte";
import type { Grouping } from "./similarity";
import type {
  DeviceFocus,
  Departure,
  ProducerId,
  TrashRow,
} from "./signals.svelte";

export type FieldPlace = PlaceId | "index";
export type AboutPhase = "available" | "installing" | "current";
export type BackupMode = "idle" | "export" | "exported" | "verify" | "unfold";

export interface Light {
  id: string;
  name: string;
  note: string;
  relayed: boolean;
}

export interface World {
  analysis: {
    on(producer: ProducerId): boolean;
    preview(): ProducerId | null;
    reading(): ReadonlySet<string>;
    grouping(): Grouping | null;
    reads(id: string): StoredReads | undefined;
  };
  devices: {
    lights(): Light[];
    syncAt(): number;
    syncUntil(): number;
    offWifi(): boolean;
    pair(): ConflictView | null;
    focus(): DeviceFocus | null;
  };
  trash: {
    rows(): TrashRow[];
    shown(): ReadonlySet<string>;
    hover(): string | null;
    confirm(): string | null;
    lifted(): Record<string, Departure>;
    gone(): Record<string, Departure>;
  };
  backup: { stack(now: number): number };
  about: { phase(): AboutPhase };
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const ease = (t: number) => t * t * (3 - 2 * t);

export const SOON_DAYS = 7;
export const SYNC_WINDOW_MS = 4200;
const FALLBACK_CARD_HEIGHT = 190;
const TRAVEL_SECONDS = 2.4;
const STAGGER_SECONDS = 1.3;

const SPOTS = {
  wide: {
    self: [0.5, 0.56],
    others: [
      [0.84, 0.24],
      [0.16, 0.2],
      [0.86, 0.66],
      [0.14, 0.64],
      [0.5, 0.12],
    ],
  },
  tall: {
    self: [0.5, 0.62],
    others: [
      [0.86, 0.3],
      [0.14, 0.26],
      [0.86, 0.5],
      [0.14, 0.48],
      [0.5, 0.14],
    ],
  },
} as const;

export const isWideRect = (rect: Rect) => rect.w / rect.h > 1.1;

export function lightSpots(rect: Rect, others: number) {
  const set = isWideRect(rect) ? SPOTS.wide : SPOTS.tall;
  return {
    self: set.self,
    others: set.others.slice(0, Math.max(0, others)),
  };
}

export const TRASH_AXIS = {
  wide: { from: [0.24, 0.74], to: [0.8, 0.26] },
  tall: { from: [0.2, 0.72], to: [0.8, 0.3] },
} as const;

export const photoLike = (item: FieldItem) => item.memory.type === "image";

export function affects(
  item: FieldItem,
  producer: ProducerId,
  reads: StoredReads | undefined,
): boolean {
  switch (producer) {
    case "embedding":
      return true;
    case "ocr":
      return (reads?.words.length ?? 0) > 0;
    case "tag_synthesis":
      return (reads?.tags.length ?? 0) > 0;
    default:
      return photoLike(item);
  }
}

export const neutralPose: PoseFn = (_item, home) => ({
  u: home.u,
  v: home.v,
  z: home.z,
  o: 0.86,
  fx: 0,
});

export function blend(a: Pose, b: Pose, w: number): Pose {
  return {
    u: lerp(a.u, b.u, w),
    v: lerp(a.v, b.v, w),
    z: lerp(a.z, b.z, w),
    o: lerp(a.o, b.o, w),
    s: lerp(a.s ?? 1, b.s ?? 1, w),
    r: lerp(a.r ?? 0, b.r ?? 0, w),
    sway: lerp(a.sway ?? 1, b.sway ?? 1, w),
    fx: lerp(a.fx ?? 1, b.fx ?? 1, w),
  };
}

export function createPoses(world: World) {
  const analysisPose: PoseFn = (item, home, ctx) => {
    const a = world.analysis;
    const preview = a.preview();
    const reading = a.reading().has(item.id);
    if (!preview && !reading) return neutralPose(item, home, ctx);
    let { u, v, z } = home;
    let o = 0.86;
    let s = 1;
    const grouping = preview === "embedding" ? a.grouping() : null;
    if (grouping) {
      const spot = clusterSpot(
        item,
        grouping.group.get(item.id) ?? item.group,
        grouping.index.get(item.id) ?? item.groupIndex,
        ctx.rect,
      );
      u = spot.u;
      v = spot.v;
      s = 0.88;
    }
    if (reading) {
      z = 1.12;
      o = 1;
      s = 1.2;
    }
    if (preview) {
      if (affects(item, preview, a.reads(item.id))) {
        o = 1;
        z = 1.3;
        s *= 1.24;
      } else {
        o *= 0.4;
        z = Math.min(z, 0.8);
      }
    }
    return { u, v, z, o, s };
  };

  const devicesPose: PoseFn = (item, home, ctx) => {
    const d = world.devices;
    const lights = d.lights();
    const spots = lightSpots(ctx.rect, lights.length);
    const pair = d.pair();
    const wide = isWideRect(ctx.rect);
    if (item.id === MINE_ID || item.id === THEIRS_ID) {
      const both = !!(pair?.mine && pair.theirs);
      const y = wide ? 0.86 : 0.84;
      const grow = d.focus() === "conflict" ? 1.14 : 1;
      const base = wide ? 1.05 : 0.95;
      if (item.id === MINE_ID) {
        return {
          u: both ? (wide ? 0.38 : 0.33) : 0.5,
          v: y,
          z: 1,
          o: pair?.mine ? 1 : 0,
          s: base * grow,
        };
      }
      return {
        u: both ? (wide ? 0.62 : 0.67) : 0.5,
        v: y,
        z: 1,
        o: pair?.theirs ? 1 : 0,
        s: base * grow,
      };
    }
    const quiet = d.focus() === "conflict" ? 0.5 : 1;
    const idle: Pose = {
      u: home.u,
      v: home.v,
      z: home.z * 0.45,
      o: 0.2 * quiet,
    };
    if (item.order % 2 !== 0 || lights.length === 0) return idle;
    const light = lights[(item.order >> 1) % lights.length];
    const target = spots.others[lights.indexOf(light)];
    const inbound = item.order % 8 >= 4;
    const from = inbound ? target : spots.self;
    const to = inbound ? spots.self : target;
    const stalled = light.relayed && d.offWifi();
    const active = ctx.now < d.syncUntil();
    const elapsed = (ctx.now - d.syncAt()) / 1000;
    const local = ctx.still
      ? active
        ? 1.1 + item.rank
        : -1
      : elapsed - item.rank * STAGGER_SECONDS;
    if (!active || stalled || local < 0) {
      return { ...idle, o: (stalled ? 0.12 : 0.2) * quiet };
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

  let axisFrame: { now: number; slots: Map<string, AxisSlot> } | null = null;
  let axisMemo: { key: string; slots: Map<string, AxisSlot> } | null = null;

  function axisSlots(ctx: Ctx) {
    if (axisFrame?.now === ctx.now) return axisFrame.slots;
    const t = world.trash;
    const shown = t.shown();
    const entries = new Map<string, TrashEntry>();
    const add = (id: string, days: number) => {
      if (!shown.has(id) || entries.has(id)) return;
      entries.set(id, {
        id,
        days,
        height: ctx.heightOf?.(id) || FALLBACK_CARD_HEIGHT,
      });
    };
    for (const row of t.rows()) add(row.id, row.days);
    for (const [id, departure] of Object.entries(t.lifted())) {
      add(id, departure.days);
    }
    for (const [id, departure] of Object.entries(t.gone())) {
      add(id, departure.days);
    }
    const list = [...entries.values()];
    const key = [
      Math.round(ctx.rect.w),
      Math.round(ctx.rect.h),
      ctx.unit.toFixed(3),
      ...list.map(
        entry => `${entry.id}:${entry.days}:${Math.round(entry.height)}`,
      ),
    ].join("|");
    if (axisMemo?.key !== key) {
      const ends = isWideRect(ctx.rect) ? TRASH_AXIS.wide : TRASH_AXIS.tall;
      axisMemo = {
        key,
        slots: layoutTrashAxis(list, {
          from: ends.from,
          to: ends.to,
          width: ctx.rect.w,
          height: ctx.rect.h,
          unit: ctx.unit,
        }),
      };
    }
    axisFrame = { now: ctx.now, slots: axisMemo.slots };
    return axisMemo.slots;
  }

  const trashPose: PoseFn = (item, home, ctx) => {
    const t = world.trash;
    const row = t.rows().find(candidate => candidate.id === item.id);
    const lifted = t.lifted()[item.id];
    const gone = t.gone()[item.id];
    const departed = lifted ?? gone;
    const days = row?.days ?? departed?.days;
    if (days === undefined) {
      return { u: home.u, v: home.v, z: 0.05 + home.z * 0.3, o: 0.16 };
    }
    const slot = axisSlots(ctx).get(item.id);
    if (!slot && !departed) {
      return { u: home.u, v: home.v, z: 0.05 + home.z * 0.3, o: 0.16, fx: 0 };
    }
    const ends = isWideRect(ctx.rect) ? TRASH_AXIS.wide : TRASH_AXIS.tall;
    const f = clamp(days / LIFE_DAYS);
    const dx = (ends.to[0] - ends.from[0]) * ctx.rect.w;
    const dy = (ends.to[1] - ends.from[1]) * ctx.rect.h;
    const length = Math.hypot(dx, dy);
    const live = ctx.still ? 0 : Math.sin(ctx.t * 0.12 + item.phase) * 0.005;
    const hovered = t.hover() === item.id;
    const pull = t.confirm() === "empty" ? 0.22 : 0;
    const baseU = slot ? lerp(ends.from[0], ends.to[0], slot.position) : home.u;
    const baseV = slot ? lerp(ends.from[1], ends.to[1], slot.position) : home.v;
    const reach = slot ? (slot.side * slot.offset) / length : 0;
    let pose: Pose = {
      u: lerp(baseU - (reach * dy) / ctx.rect.w, 0.5, pull),
      v: lerp(baseV + (reach * dx) / ctx.rect.h + live, 0.5, pull),
      z: depthOf(days) + (hovered ? 0.35 : 0),
      o: 0.34 + 0.66 * Math.pow(f, 0.7),
      s: hovered ? 1.15 : 1,
      sway: 0.35,
    };
    if (gone) pose = { u: pose.u, v: pose.v, z: 0.02, o: 0, s: 0.5 };
    if (lifted) {
      const elapsed = ctx.now - lifted.at;
      pose = {
        u: pose.u,
        v: pose.v - 0.1,
        z: 1.3,
        o: elapsed < 900 ? 1 : 0,
        s: 1.35,
        sway: 0,
      };
    }
    return pose;
  };

  const backupPose: PoseFn = (item, home, ctx) => {
    const stack = world.backup.stack(ctx.now);
    const sp = ease(clamp(stack * 1.7 - item.rank * 0.7));
    const jitter = ((item.order * 37) % 11) - 5;
    const stackU = 0.5 + (((item.order * 13) % 7) - 3) * 0.0035;
    const stackV = 0.5 - item.order * 0.0028;
    return {
      u: lerp(home.u, stackU, sp),
      v: lerp(home.v, stackV, sp),
      z: lerp(home.z, 0.6 + item.order * 0.011, sp),
      o: lerp(0.86, 0.98, sp),
      s: lerp(1, 1.12, sp),
      r: lerp(0, jitter * 0.45, sp),
      sway: 1 - sp,
    };
  };

  const aboutPose: PoseFn = (item, home, ctx) => {
    if (world.about.phase() !== "installing")
      return neutralPose(item, home, ctx);
    const ring = Math.hypot(home.u - 0.5, home.v - 0.5);
    const away = clamp((0.34 - ring) / 0.2);
    return {
      u: lerp(home.u, home.u + (home.u - 0.5) * 0.12, away),
      v: lerp(home.v, home.v + (home.v - 0.5) * 0.12, away),
      z: home.z,
      o: 0.86 * (1 - away * 0.7),
      sway: 0.2,
    };
  };

  const poses: Record<FieldPlace, PoseFn> = {
    index: neutralPose,
    writing: neutralPose,
    analysis: analysisPose,
    privacy: neutralPose,
    devices: devicesPose,
    trash: trashPose,
    backup: backupPose,
    about: aboutPose,
    display: neutralPose,
  };

  return {
    poseOf(place: FieldPlace, hover: FieldPlace | null): PoseFn {
      const own = poses[place];
      if (!hover || hover === place) return own;
      const other = poses[hover];
      return (item: FieldItem, home: Home, ctx: Ctx) =>
        blend(own(item, home, ctx), other(item, home, ctx), 0.55);
    },
  };
}
