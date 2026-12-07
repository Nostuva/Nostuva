import { warn } from "@tauri-apps/plugin-log";
import {
  sessionPatchMemory,
  type ProtectedPatch,
} from "$lib/commands/protectedSpaces";

interface Held {
  patch: ProtectedPatch;
  heads: string[] | undefined;
}

const held = new Map<string, Map<string, Held>>();

export function holdUnsaved(
  spaceId: string,
  memoryId: string,
  patch: ProtectedPatch,
  heads: string[] | undefined,
) {
  const space = held.get(spaceId) ?? new Map<string, Held>();
  const before = space.get(memoryId);
  space.set(memoryId, {
    patch: { ...before?.patch, ...patch },
    heads: before?.heads ?? heads,
  });
  held.set(spaceId, space);
}

export function forgetSaved(
  spaceId: string,
  memoryId: string,
  patch: ProtectedPatch,
) {
  const space = held.get(spaceId);
  const kept = space?.get(memoryId);
  if (!space || !kept) return;
  const saved = new Set(Object.keys(patch));
  const left = Object.fromEntries(
    Object.entries(kept.patch).filter(([field]) => !saved.has(field)),
  ) as ProtectedPatch;
  if (Object.keys(left).length === 0) space.delete(memoryId);
  else space.set(memoryId, { ...kept, patch: left });
  if (space.size === 0) held.delete(spaceId);
}

export function hasUnsaved(spaceId: string): boolean {
  return held.has(spaceId);
}

export interface HeldOutcome {
  saved: number;
  refused: number;
}

export async function saveHeldEdits(
  spaceId: string,
  epoch: number,
): Promise<HeldOutcome> {
  const outcome: HeldOutcome = { saved: 0, refused: 0 };
  const space = held.get(spaceId);
  if (!space) return outcome;
  for (const [memoryId, { patch, heads }] of [...space]) {
    try {
      await sessionPatchMemory(
        spaceId,
        epoch,
        memoryId,
        patch,
        undefined,
        heads,
      );
      forgetSaved(spaceId, memoryId, patch);
      outcome.saved += 1;
    } catch (error) {
      outcome.refused += 1;
      void warn(`Held protected edits were not saved: ${String(error)}`);
    }
  }
  return outcome;
}
