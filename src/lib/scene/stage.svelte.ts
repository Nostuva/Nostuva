import { getContext, setContext } from "svelte";
import type { Framing } from "./room/framing";
import type { RoomPhase } from "./room/phase";
import type { Veil } from "./room/interlude";

export interface StageBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

const stage = $state({
  box: null as StageBox | null,
  framing: null as Framing | null,
  gardenFraming: null as Framing | null,
  heldCount: null as number | null,
  phase: "waiting" as RoomPhase,
  veil: { stage: "done", darkness: 0, cover: 0 } as Veil,
  veilPublished: false,
});

function sameBox(a: StageBox | null, b: StageBox): boolean {
  return (
    !!a &&
    a.left === b.left &&
    a.top === b.top &&
    a.width === b.width &&
    a.height === b.height
  );
}

export const sceneStage = {
  get box() {
    return stage.box;
  },
  get framing() {
    return stage.framing;
  },
  get gardenFraming() {
    return stage.gardenFraming;
  },
  get heldCount() {
    return stage.heldCount;
  },
  get phase() {
    return stage.phase;
  },
  get veil() {
    return stage.veil;
  },
  get veilPublished() {
    return stage.veilPublished;
  },
};

export type StageView = Omit<typeof sceneStage, "veilPublished">;

const STILL_STAGE = Symbol("still-stage");

export function provideStillStage(view: StageView): void {
  setContext(STILL_STAGE, view);
}

export function stageView(): StageView {
  return getContext<StageView | undefined>(STILL_STAGE) ?? sceneStage;
}

export function publishBox(box: StageBox): void {
  if (!sameBox(stage.box, box)) stage.box = box;
}

export function publishFraming(framing: Framing): void {
  const known = stage.framing;
  if (
    known &&
    known.scale === framing.scale &&
    known.offsetX === framing.offsetX &&
    known.offsetY === framing.offsetY
  )
    return;
  stage.framing = framing;
}

export function publishGardenFraming(framing: Framing | null): void {
  const known = stage.gardenFraming;
  if (
    known &&
    framing &&
    known.scale === framing.scale &&
    known.offsetX === framing.offsetX &&
    known.offsetY === framing.offsetY
  )
    return;
  stage.gardenFraming = framing;
}

export function publishHeldCount(heldCount: number | null): void {
  if (stage.heldCount !== heldCount) stage.heldCount = heldCount;
}

export function publishPhase(phase: RoomPhase): void {
  if (stage.phase !== phase) stage.phase = phase;
}

export function publishVeil(veil: Veil): void {
  if (!stage.veilPublished) stage.veilPublished = true;
  const known = stage.veil;
  if (
    known.stage === veil.stage &&
    Math.abs(known.darkness - veil.darkness) < 0.002 &&
    Math.abs(known.cover - veil.cover) < 0.002
  )
    return;
  stage.veil = { ...veil };
}

export function clearStage(): void {
  stage.box = null;
  stage.framing = null;
  stage.phase = "waiting";
  stage.veil = { stage: "done", darkness: 0, cover: 0 };
  stage.veilPublished = false;
}
