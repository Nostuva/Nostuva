import type { SeenStore } from "../room/seen";
import { smoothstep } from "./garden";
import {
  BLACK_SECONDS,
  DARKEN_SECONDS,
  FADE_SECONDS,
  type Veil,
} from "../room/interlude";

export const PERIOD_DAYS = 10;
export const LEAD_SECONDS = 3;

// The owner (2026-11-12): the countdown's curtain, scaled from 9 s to 5 s with the same proportions.
const CURTAIN_SCALE = 5 / 9;
export const CURTAIN = {
  darken: DARKEN_SECONDS * CURTAIN_SCALE,
  blackUntil: BLACK_SECONDS * CURTAIN_SCALE,
  fade: FADE_SECONDS * CURTAIN_SCALE,
};

export interface GardenState {
  period: number;
  months: number;
  count: number;
}

export interface Marks {
  pebbles: number;
  years: number;
}

export type Opening =
  | { kind: "current" }
  | { kind: "arrival" }
  | { kind: "dim"; from: GardenState; lead: number };

export function monthsBetween(start: string, today: string): number {
  const [sy, sm, sd] = start.split("-").map(Number);
  const [ty, tm, td] = today.split("-").map(Number);
  const lastDay = new Date(Date.UTC(ty, tm, 0)).getUTCDate();
  const complete = td >= Math.min(sd, lastDay);
  return Math.max(0, (ty - sy) * 12 + (tm - sm) - (complete ? 0 : 1));
}

export function gardenState(
  count: number,
  start: string,
  today: string,
): GardenState {
  return {
    period: Math.floor(Math.max(0, count - 1) / PERIOD_DAYS),
    months: monthsBetween(start, today),
    count,
  };
}

export function ducksPeriod(state: GardenState): boolean {
  return state.period % 2 === 1;
}

export function marksOf(state: GardenState): Marks {
  return {
    pebbles: state.months % 12,
    years: Math.min(1, Math.floor(state.months / 12)),
  };
}

export function openingFor(
  shown: GardenState | null,
  current: GardenState,
): Opening {
  if (!shown) return { kind: "current" };
  const periods = current.period - shown.period;
  const months = current.months - shown.months;
  if (periods < 0 || months < 0 || periods + months === 0)
    return { kind: "current" };
  if (periods + months > 1)
    return { kind: "dim", from: shown, lead: LEAD_SECONDS };
  if (periods === 1 && ducksPeriod(current)) return { kind: "arrival" };
  return { kind: "dim", from: shown, lead: LEAD_SECONDS };
}

export function openingStill(
  shown: GardenState | null,
  current: GardenState,
  moving: boolean,
): "waiting" | "resting" {
  const opening = moving ? openingFor(shown, current) : null;
  if (opening?.kind === "arrival") return "waiting";
  const first = opening?.kind === "dim" ? opening.from : current;
  return ducksPeriod(first) ? "resting" : "waiting";
}

const PREFIX = "nostuva:garden:";

export function shownState(
  store: SeenStore | null,
  memoryId: string,
  start: string,
): GardenState | null {
  try {
    const record = JSON.parse(store?.getItem(PREFIX + memoryId) ?? "null");
    if (!record || record.start !== start) return null;
    return {
      period: record.period,
      months: record.months,
      count: record.count,
    };
  } catch {
    return null;
  }
}

export function recordShown(
  store: SeenStore | null,
  memoryId: string,
  start: string,
  state: GardenState,
): void {
  store?.setItem(PREFIX + memoryId, JSON.stringify({ start, ...state }));
}

export function curtainAt(seconds: number): Veil {
  if (seconds < 0 || seconds >= curtainLength())
    return { stage: "done", darkness: 0, cover: 0 };
  if (seconds < CURTAIN.darken)
    return { stage: "darken", darkness: seconds / CURTAIN.darken, cover: 0 };
  if (seconds < CURTAIN.blackUntil)
    return { stage: "black", darkness: 1, cover: 1 };
  const fading = (seconds - CURTAIN.blackUntil) / CURTAIN.fade;
  return { stage: "fade", darkness: 0, cover: 1 - smoothstep(fading) };
}

export function crossFadeAt(seconds: number): number {
  return smoothstep(
    (seconds - CURTAIN.darken) / (CURTAIN.blackUntil - CURTAIN.darken),
  );
}

export function curtainLength(): number {
  return CURTAIN.blackUntil + CURTAIN.fade;
}

export const YEAR_INDEX = 12;

export function shownWeights(from: Marks, to: Marks, mix = 1): number[] {
  const shown = (marks: Marks, index: number) =>
    (index >= 1 && index <= marks.pebbles) ||
    (index === YEAR_INDEX && marks.years >= 1)
      ? 1
      : 0;
  return Array.from({ length: YEAR_INDEX + 1 }, (_, index) => {
    const a = shown(from, index);
    return a + (shown(to, index) - a) * smoothstep(mix);
  });
}
