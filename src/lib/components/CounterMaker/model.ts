import { ROOM_SCENE, type RoomSceneId } from "../../scene/sceneSettings";
import type {
  CounterKind,
  CounterMeta,
  CreateCounterInput,
} from "../../types/counters";

export const COUNTER_MAKER_ROUTE = "/new/counter";

export interface KindChoice {
  kind: CounterKind;
  label: string;
}

export const KIND_CHOICES: readonly KindChoice[] = [
  { kind: "decrease", label: "Days until" },
  { kind: "increase_auto", label: "Days since" },
  { kind: "increase_manual", label: "Times" },
];

export interface CounterDraft {
  kind: CounterKind;
  title: string;
  startDate: string;
  targetDate: string;
  scene: RoomSceneId;
}

export type DateFieldName = "target" | "start";

export interface DateBounds {
  min: string | null;
  max: string | null;
}

export function openingDraft(today: string): CounterDraft {
  return {
    kind: "decrease",
    title: "",
    startDate: today,
    targetDate: "",
    scene: ROOM_SCENE,
  };
}

export function hasTarget(draft: CounterDraft): boolean {
  return draft.kind === "decrease" && draft.targetDate !== "";
}

export function isStartable(draft: CounterDraft): boolean {
  if (draft.kind !== "decrease") return true;
  return hasTarget(draft) && draft.targetDate >= draft.startDate;
}

export function startBounds(draft: CounterDraft, today: string): DateBounds {
  const latest = hasTarget(draft) && draft.targetDate < today;
  return { min: null, max: latest ? draft.targetDate : today };
}

export function targetBounds(draft: CounterDraft): DateBounds {
  return { min: draft.startDate, max: null };
}

const TITLE_HINTS: Record<CounterKind, string> = {
  decrease: "e.g. Launch day",
  increase_auto: "e.g. Days sober",
  increase_manual: "e.g. Push-ups",
};

export function titleHint(kind: CounterKind): string {
  return TITLE_HINTS[kind];
}

export function startLabel(kind: CounterKind): string {
  return kind === "decrease" ? "Starts" : "Since";
}

export function singleLine(text: string): string {
  return text.replace(/\r\n|[\r\n\u2028\u2029]/g, " ");
}

export function needsDiscardAsk(draft: CounterDraft): boolean {
  return draft.title.trim() !== "";
}

export function creationInput(
  draft: CounterDraft,
  today: string,
  timezone: string,
): CreateCounterInput {
  const title = singleLine(draft.title).trim();
  return {
    kind: draft.kind,
    start_date: draft.startDate || today,
    target_date: hasTarget(draft) ? draft.targetDate : null,
    scene: draft.kind === "decrease" ? draft.scene : null,
    title: title || undefined,
    timezone,
  };
}

export function draftMeta(draft: CounterDraft, timezone: string): CounterMeta {
  return {
    memory_id: "draft",
    kind: draft.kind,
    start_date: draft.startDate,
    target_date: hasTarget(draft) ? draft.targetDate : null,
    total_count: 0,
    days_count: 0,
    current_streak: 0,
    best_streak: 0,
    last_increment_date: null,
    timezone,
    text_color: null,
    glow_color: null,
    scene: draft.kind === "decrease" ? draft.scene : null,
    continue_as_since: 0,
    origin_kind: null,
    origin_start_date: null,
    origin_target_date: null,
    converted_at: null,
    created_at: 0,
    updated_at: 0,
  };
}
