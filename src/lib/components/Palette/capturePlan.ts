import type { ActionId } from "$lib/search/commands";
import type { CaptureId } from "../Shell/types";

const NEEDS_LIBRARY: readonly ActionId[] = ["select-all", "new-note"];

const CAPTURE_FOR_ACTION: Partial<Record<ActionId, CaptureId>> = {
  "add-file": "file",
  "save-link": "link",
  camera: "photo",
  voice: "voice",
};

export function runsInPlace(id: ActionId, shellMounted: boolean): boolean {
  return shellMounted || !NEEDS_LIBRARY.includes(id);
}

export function captureIdFor(id: ActionId): CaptureId | null {
  return CAPTURE_FOR_ACTION[id] ?? null;
}

export function landsAfterIngest(landOnLibrary: boolean, added: number) {
  return landOnLibrary && added > 0;
}
