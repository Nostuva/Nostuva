import { invalidate } from "$app/navigation";
import { setMemoryPinned } from "$lib/commands/memories";
import { refreshMemoryRow } from "./memoryRows.svelte";

export async function setMemoryPinAndRefresh(
  id: string,
  pinned: boolean,
): Promise<void> {
  await setMemoryPinned(id, pinned);
  await refreshMemoryRow(id);
  await invalidate(`memory:${id}`);
}
