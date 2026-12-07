export type SurgeKind =
  | "place"
  | "analysis"
  | "models"
  | "sync"
  | "net"
  | "restore"
  | "ask"
  | "gone"
  | "export"
  | "unfold"
  | "check";

export interface Surge {
  at: number;
  kind: SurgeKind;
  place: string;
  id: string;
  on: boolean;
  held?: boolean;
}

export const SURGE_MS = 1200;
const RISE_MS = 250;
const HOLD_MS = 800;

export const surgeState = $state<Surge>({
  at: -1e9,
  kind: "place",
  place: "index",
  id: "",
  on: true,
  held: false,
});

export function startSurge(
  kind: SurgeKind,
  place: string,
  id = "",
  on = true,
  now = performance.now(),
) {
  const continuing =
    kind === "place" &&
    surgeState.kind === "place" &&
    surgeState.place === place &&
    (surgeState.held || now - surgeState.at < SURGE_MS);
  if (continuing) return;
  surgeState.at = now;
  surgeState.kind = kind;
  surgeState.place = place;
  surgeState.id = id;
  surgeState.on = on;
  surgeState.held = false;
}

export function holdSurge(now = performance.now()) {
  if (surgeState.kind !== "place" || now - surgeState.at > HOLD_MS) return;
  surgeState.held = true;
}

export function releaseSurge(now = performance.now()) {
  if (!surgeState.held) return;
  surgeState.held = false;
  surgeState.at = now - HOLD_MS;
}

const smooth = (value: number) => {
  const clamped = Math.min(1, Math.max(0, value));
  return clamped * clamped * (3 - 2 * clamped);
};

export function surgeEnvelope(elapsed: number, held = false): number {
  if (elapsed < 0) return 0;
  if (held && elapsed >= RISE_MS) return 1;
  if (elapsed > SURGE_MS) return 0;
  if (elapsed < RISE_MS) return smooth(elapsed / RISE_MS);
  if (elapsed < HOLD_MS) return 1;
  return smooth(1 - (elapsed - HOLD_MS) / (SURGE_MS - HOLD_MS));
}
