import type {
  Ctx,
  FieldItem,
  Home,
  Pose,
  PoseFn,
} from "$lib/components/Field/types";
import { documentInfo } from "../../MemoryCard/documentProps";
import { MINE_ID, THEIRS_ID } from "../fx/conflictIds";
import {
  affects,
  blend,
  photoLike,
  type createPoses,
  type FieldPlace,
} from "../fx/poses";
import type { StoredReads } from "../fx/reads.svelte";
import type { Departure, ProducerId } from "../fx/signals.svelte";
import { SURGE_MS, surgeEnvelope, type Surge } from "./surge.svelte";
import type { ClearZones } from "./zones";

const UNIT_MUL = 1.45;
const REST_SCALE = 1.55;
const FORWARD = 1.2;
const FAR_DEPTH = 0.3;
const FAR_SCALE = 1.4;
const FAR_OPACITY = 0.8;
const SURGE_OPACITY_CAP = 0.82;
const SYNC_SPEED = 2.6;
const OPEN_MS = 700;
const EXPORT_MS = 800;
const HOLD_MS = 800;
const LIFT_MS = 1200;
const SINK_START_MS = 260;
const SINK_MS = 940;
const PAPER_OPACITY: Record<string, number> = {
  note: 0.5,
  document: 0.5,
  link: 0.7,
  counter: 0.6,
  voice: 0.6,
  file: 0.6,
};

const isPictured = (item: FieldItem) =>
  item.memory.type === "image" ||
  item.memory.type === "video" ||
  (item.memory.type === "document" &&
    documentInfo(item.memory).mimeType === "application/pdf");

const isConflictCard = (item: FieldItem) =>
  item.id === MINE_ID || item.id === THEIRS_ID;

const smooth = (value: number) => {
  const clamped = Math.min(1, Math.max(0, value));
  return clamped * clamped * (3 - 2 * clamped);
};

type Poses = ReturnType<typeof createPoses>;

export interface DeepDeps {
  poses: Poses;
  surgePoses: Poses;
  surge: () => Surge;
  zones: ClearZones;
  reads: (id: string) => StoredReads | undefined;
  lifted: () => Record<string, Departure>;
  gone: () => Record<string, Departure>;
}

export function createDeepPose(deps: DeepDeps): PoseFn {
  const homes = new Map<string, Home>();

  function restOf(item: FieldItem, home: Home, ctx: Ctx): Pose {
    const clear = deps.zones.clearance(
      item.id,
      home.u,
      home.v,
      ctx.rect.w,
      ctx.rect.h,
      ctx.now,
      ctx.unit * (0.36 + 0.62 * FAR_DEPTH) * FAR_SCALE * UNIT_MUL,
    );
    return {
      u: home.u,
      v: home.v,
      z: FAR_DEPTH,
      o: FAR_OPACITY * (PAPER_OPACITY[item.memory.type] ?? 1) * clear,
      s: FAR_SCALE * UNIT_MUL,
      sway: 0.5,
      fx: 0,
    };
  }

  function departing(item: FieldItem, ctx: Ctx): Pose | null {
    const lifted = deps.lifted()[item.id];
    const gone = deps.gone()[item.id];
    if (!lifted && !gone) return null;
    if (ctx.still) return { u: 0.5, v: 0.5, z: 0, o: 0 };
    const here = homes.get(item.id);
    if (!here) return null;
    if (lifted) {
      const elapsed = ctx.now - lifted.at;
      return {
        u: here.u + (0.5 - here.u) * 0.7 * smooth(elapsed / 500),
        v: Math.min(here.v, 0.78) - 0.3 * smooth(elapsed / LIFT_MS),
        z: 1.1,
        o: 0.82 * (1 - smooth((elapsed - 650) / 550)),
        s: REST_SCALE * UNIT_MUL * (1 + 0.45 * smooth(elapsed / 300)),
        sway: 0.3,
      };
    }
    const elapsed = ctx.now - gone!.at;
    const sink = smooth((elapsed - SINK_START_MS) / SINK_MS);
    return {
      u: here.u + (0.5 - here.u) * 0.5,
      v: Math.min(here.v, 0.7) + 0.14 * sink,
      z: 1 - 0.7 * sink,
      o: 0.82 * (1 - smooth((elapsed - 520) / 680)),
      s: REST_SCALE * UNIT_MUL * (1.3 - 0.75 * sink),
      sway: 0.3,
    };
  }

  function carriesOverlay(item: FieldItem, surge: Surge): boolean {
    if (isPictured(item)) return true;
    const reads = deps.reads(item.id);
    switch (surge.kind) {
      case "ask":
        return true;
      case "sync":
      case "net":
        return isConflictCard(item);
      case "analysis":
        return (
          surge.id !== "embedding" &&
          affects(item, surge.id as ProducerId, reads)
        );
      case "place":
        return surge.place === "trash"
          ? true
          : surge.place === "devices"
            ? isConflictCard(item)
            : surge.place === "analysis" && affects(item, "ocr", reads);
      default:
        return false;
    }
  }

  function actor(
    item: FieldItem,
    home: Home,
    ctx: Ctx,
    surge: Surge,
  ): Pose | null {
    const elapsed = ctx.now - surge.at;
    switch (surge.kind) {
      case "place":
        return deps.poses.poseOf(surge.place as FieldPlace, null)(
          item,
          home,
          ctx,
        );
      case "analysis":
        return affects(item, surge.id as ProducerId, deps.reads(item.id))
          ? deps.surgePoses.poseOf("analysis", null)(item, home, ctx)
          : null;
      case "models":
        return photoLike(item)
          ? deps.surgePoses.poseOf("analysis", null)(item, home, ctx)
          : null;
      case "sync":
      case "net":
        return deps.surgePoses.poseOf("devices", null)(item, home, {
          ...ctx,
          now: surge.at + elapsed * SYNC_SPEED,
        });
      case "ask":
        return item.id === surge.id || surge.id === "empty"
          ? deps.poses.poseOf("trash", null)(item, home, ctx)
          : null;
      case "export":
        return deps.surgePoses.poseOf("backup", null)(item, home, ctx);
      case "check":
        return deps.surgePoses.poseOf("about", null)(item, home, ctx);
      default:
        return null;
    }
  }

  return (item, home, ctx) => {
    homes.set(item.id, home);
    const rest = restOf(item, home, ctx);
    const own = departing(item, ctx);
    if (own) return own;
    const surge = deps.surge();
    if (surge.kind === "restore" || surge.kind === "gone") return rest;
    const elapsed = ctx.now - surge.at;
    if (surge.kind === "unfold") {
      if (ctx.still || elapsed > SURGE_MS) return rest;
      const level =
        elapsed < HOLD_MS ? 1 : smooth(1 - (elapsed - HOLD_MS) / 400);
      const opened = deps.surgePoses.poseOf("backup", null)(item, home, ctx);
      return blend(
        rest,
        {
          ...opened,
          z: Math.max(opened.z, 0.8),
          s: REST_SCALE * UNIT_MUL * (opened.s ?? 1),
        },
        level,
      );
    }
    const level = ctx.still ? 0 : surgeEnvelope(elapsed, surge.held);
    if (level < 0.002) return rest;
    if (!carriesOverlay(item, surge)) return rest;
    const target = actor(item, home, ctx, surge);
    if (!target) return rest;
    const lit = target.o >= 0.5;
    return blend(
      rest,
      {
        ...target,
        z: lit ? Math.max(target.z, 0.85) : target.z,
        o: Math.min(target.o, SURGE_OPACITY_CAP),
        s: REST_SCALE * UNIT_MUL * (target.s ?? 1) * (lit ? FORWARD : 1),
        sway: 0.4,
        fx: 1,
      },
      level,
    );
  };
}

export function surgeStack(surge: Surge, now: number): number {
  const elapsed = now - surge.at;
  return surge.kind === "unfold"
    ? 1 - smooth(elapsed / OPEN_MS)
    : smooth(elapsed / EXPORT_MS);
}
