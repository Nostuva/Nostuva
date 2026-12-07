import type { Memory } from "$types";

export type ProducerId = "color" | "embedding" | "ocr" | "tag_synthesis";

export type DeviceFocus = "conflict" | "recovery" | `device-${number}`;

export interface TrashRow {
  id: string;
  days: number;
  memory: Memory;
}

export interface Departure {
  at: number;
  days: number;
  memory: Memory;
}

export type ExportPhase = "idle" | "running" | "done";
export type RestorePhase = "idle" | "verifying" | "unfolding";

const DONE_HOLD_MS = 1600;
const UNFOLD_MS = 1500;
const LEAVE_MS = 1500;

export const placeSignals = $state({
  producer: null as ProducerId | null,
  readPreview: false,
  arrivedAt: -1e9,
  syncAt: -1e9,
  phraseWords: 0,
  deviceFocus: null as DeviceFocus | null,
  trashRows: [] as TrashRow[],
  trashHover: null as string | null,
  trashConfirm: null as string | null,
  lifted: {} as Record<string, Departure>,
  gone: {} as Record<string, Departure>,
  backupFocus: null as "export" | "restore" | null,
  exportPhase: "idle" as ExportPhase,
  restorePhase: "idle" as RestorePhase,
  backupAt: -1e9,
});

export function previewProducer(id: ProducerId | null) {
  placeSignals.producer = id;
}

export function previewReading(on: boolean) {
  placeSignals.readPreview = on;
}

export const ARRIVAL_PULSE_MS = 1600;

export function arrivalIsCurrent(at: number, now: number): boolean {
  return at > 0 && now - at < ARRIVAL_PULSE_MS;
}

export function noteModelArrival() {
  placeSignals.arrivedAt = performance.now();
}

export function noteSync() {
  placeSignals.syncAt = performance.now();
}

export function noteDeviceFocus(focus: DeviceFocus | null) {
  placeSignals.deviceFocus = focus;
}

export function notePhrase(value: string) {
  placeSignals.phraseWords = value.trim().split(/\s+/).filter(Boolean).length;
}

export function noteTrashRows(rows: TrashRow[]) {
  placeSignals.trashRows = rows;
}

export function noteTrashHover(id: string | null) {
  placeSignals.trashHover = id;
}

export function noteTrashConfirm(id: string | null) {
  placeSignals.trashConfirm = id;
}

function depart(
  bucket: Record<string, Departure>,
  id: string,
  row: TrashRow | undefined,
) {
  if (!row) return;
  bucket[id] = { at: performance.now(), days: row.days, memory: row.memory };
  setTimeout(() => delete bucket[id], LEAVE_MS);
}

export function noteRestored(ids: string[]) {
  for (const id of ids) {
    depart(
      placeSignals.lifted,
      id,
      placeSignals.trashRows.find(row => row.id === id),
    );
  }
}

export function noteDeleted(ids: string[]) {
  for (const id of ids) {
    depart(
      placeSignals.gone,
      id,
      placeSignals.trashRows.find(row => row.id === id),
    );
  }
}

export function noteBackupFocus(focus: "export" | "restore" | null) {
  placeSignals.backupFocus = focus;
}

export function beginExport() {
  placeSignals.exportPhase = "running";
  placeSignals.restorePhase = "idle";
  placeSignals.backupAt = performance.now();
}

export function endExport(saved: boolean) {
  if (!saved) {
    placeSignals.exportPhase = "idle";
    placeSignals.backupAt = performance.now();
    return;
  }
  placeSignals.exportPhase = "done";
  placeSignals.backupAt = performance.now();
  setTimeout(() => {
    if (placeSignals.exportPhase === "done") {
      placeSignals.exportPhase = "idle";
      placeSignals.backupAt = performance.now();
    }
  }, DONE_HOLD_MS);
}

export function beginVerify() {
  placeSignals.restorePhase = "verifying";
  placeSignals.exportPhase = "idle";
  placeSignals.backupAt = performance.now();
}

export function endVerify(verified: boolean) {
  placeSignals.backupAt = performance.now();
  if (!verified) {
    placeSignals.restorePhase = "idle";
    return;
  }
  placeSignals.restorePhase = "unfolding";
  setTimeout(() => {
    if (placeSignals.restorePhase === "unfolding") {
      placeSignals.restorePhase = "idle";
      placeSignals.backupAt = performance.now();
    }
  }, UNFOLD_MS);
}

/** Rows that preview the field: the most recent row still hovered or focused wins. */
function latestActive<T>(apply: (id: T | null) => void) {
  const active: T[] = [];
  return (id: T, on: boolean) => {
    const at = active.indexOf(id);
    if (at >= 0) active.splice(at, 1);
    if (on) active.push(id);
    apply(active.at(-1) ?? null);
  };
}

export const previewProducerRow = latestActive<ProducerId>(previewProducer);
export const previewBackupRow = latestActive<"export" | "restore">(
  noteBackupFocus,
);

export function resetSignals() {
  placeSignals.producer = null;
  placeSignals.readPreview = false;
  placeSignals.deviceFocus = null;
  placeSignals.trashHover = null;
  placeSignals.trashConfirm = null;
  placeSignals.backupFocus = null;
}
