import type { NoteCounts } from "./dock/status";

export type CountMode = "characters" | "words" | "hidden";

const COUNT_ORDER: readonly CountMode[] = ["characters", "words", "hidden"];

export function nextCountMode(mode: CountMode): CountMode {
  const index = COUNT_ORDER.indexOf(mode);
  return COUNT_ORDER[(index + 1) % COUNT_ORDER.length];
}

const NUMBER = new Intl.NumberFormat("en-US");

export interface CountParts {
  figure: string;
  unit: string;
  shortUnit: string;
}

export function countParts(
  mode: CountMode,
  counts: NoteCounts,
): CountParts | null {
  if (mode === "hidden") return null;
  const words = mode === "words";
  const value = words ? counts.words : counts.characters;
  const one = words ? "word" : "character";
  return {
    figure: NUMBER.format(value),
    unit: value === 1 ? one : `${one}s`,
    shortUnit: words ? (value === 1 ? "word" : "words") : "chars",
  };
}

export function countLabel(mode: CountMode, counts: NoteCounts): string | null {
  const parts = countParts(mode, counts);
  return parts ? `${parts.figure} ${parts.unit}` : null;
}

export const SAVE_PULSE_MIN_MS = 700;

export type DockForm = "row" | "full" | "minimized";

export interface DockState {
  minimized: boolean;
  expanded: boolean;
}

export type DockAction = "expand" | "collapse" | "minimize" | "restore";

export function reduceDock(state: DockState, action: DockAction): DockState {
  switch (action) {
    case "expand":
      return { minimized: false, expanded: true };
    case "collapse":
    case "restore":
      return { minimized: false, expanded: false };
    case "minimize":
      return { minimized: true, expanded: false };
  }
}

export function dockFormOf(state: DockState): DockForm {
  if (state.minimized) return "minimized";
  return state.expanded ? "full" : "row";
}

export interface FocusState {
  headerShown: boolean;
  dockMinimized: boolean;
}

export const FOCUS_MODE: FocusState = {
  headerShown: false,
  dockMinimized: true,
};

export const OPEN_PAGE: FocusState = {
  headerShown: true,
  dockMinimized: false,
};

export function inFocusMode(state: FocusState): boolean {
  return (
    state.headerShown === FOCUS_MODE.headerShown &&
    state.dockMinimized === FOCUS_MODE.dockMinimized
  );
}

export interface FocusToggle {
  next: FocusState;
  before: FocusState | null;
}

export function toggleFocus(
  current: FocusState,
  before: FocusState | null,
): FocusToggle {
  if (!inFocusMode(current)) return { next: FOCUS_MODE, before: current };
  return {
    next: before && !inFocusMode(before) ? before : OPEN_PAGE,
    before: null,
  };
}
