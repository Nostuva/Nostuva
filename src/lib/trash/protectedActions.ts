import { invalidate } from "$app/navigation";
import {
  sessionMoveIn,
  sessionMoveOut,
  sessionMoveToSpace,
  sessionRestoreMemories,
  sessionTrashMemories,
  sessionUnlockedSpaces,
} from "$lib/commands/protectedSpaces";
import { notice } from "$lib/runes/activity.svelte";
import { trashCopy } from "./copy";

async function currentEpoch(spaceId: string) {
  const session = (await sessionUnlockedSpaces()).find(
    space => space.space_id === spaceId,
  );
  if (!session)
    throw new Error("Unlock the protected space to undo this change.");
  return session.epoch;
}

export async function refreshProtectedViews() {
  await Promise.all([
    invalidate("vault:space"),
    invalidate("vault:trash"),
    invalidate("memories:list"),
    invalidate("spaces:list"),
    invalidate("space:detail"),
  ]);
}

export async function trashProtectedMemories(
  spaceId: string,
  epoch: number,
  ids: string[],
) {
  const moved = [...ids];
  await sessionTrashMemories(spaceId, epoch, moved);
  notice.undo(trashCopy.toasts.movedTitle(moved.length), async () => {
    await sessionRestoreMemories(spaceId, await currentEpoch(spaceId), moved);
    await refreshProtectedViews();
  });
  await refreshProtectedViews();
}

export async function moveProtectedMemoriesOut(
  spaceId: string,
  epoch: number,
  ids: string[],
  destinationSpaceId?: string,
) {
  const moved = await sessionMoveOut(spaceId, epoch, ids, destinationSpaceId);
  const libraryIds = moved.map(memory => memory.newId);
  notice.undo("Moved out of protection", async () => {
    await sessionMoveIn(spaceId, await currentEpoch(spaceId), libraryIds);
    await refreshProtectedViews();
  });
  await refreshProtectedViews();
}

export async function moveProtectedMemoriesBetween(
  fromSpaceId: string,
  fromEpoch: number,
  toSpaceId: string,
  toEpoch: number,
  ids: string[],
) {
  const moved = await sessionMoveToSpace(
    fromSpaceId,
    fromEpoch,
    toSpaceId,
    toEpoch,
    ids,
  );
  const targetIds = moved.map(memory => memory.newId);
  notice.undo("Moved to another protected space", async () => {
    await sessionMoveToSpace(
      toSpaceId,
      await currentEpoch(toSpaceId),
      fromSpaceId,
      await currentEpoch(fromSpaceId),
      targetIds,
    );
    await refreshProtectedViews();
  });
  await refreshProtectedViews();
}
