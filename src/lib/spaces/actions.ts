import { invalidate } from "$app/navigation";
import { addMemoriesToSpace, removeMemoryFromSpace } from "$lib/db";
import { restoreRemovedSpaceMemory } from "$lib/commands/automaticSpaces";
import { spaceNotice } from "./notice.svelte";
import { notice } from "$lib/runes/activity.svelte";

async function refresh() {
  await Promise.all([
    invalidate("space:detail"),
    invalidate("spaces:list"),
    invalidate("memories:list"),
  ]);
}

export async function removeFromSpace(
  spaceId: string,
  memoryId: string,
  onRestored?: () => Promise<void>,
  automatic = false,
) {
  await removeMemoryFromSpace(spaceId, memoryId);
  async function restore() {
    if (automatic) await restoreRemovedSpaceMemory(spaceId, memoryId);
    else await addMemoriesToSpace(spaceId, [memoryId]);
    await refresh();
    await onRestored?.();
  }
  if (automatic)
    spaceNotice.show(
      "Removed from space",
      "Undo",
      restore,
      "It stays out even when it matches. Restore it in Edit search.",
    );
  else notice.undo("Removed from space", restore);
  await refresh();
}
