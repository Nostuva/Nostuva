import { SvelteMap } from "svelte/reactivity";
import { warn } from "@tauri-apps/plugin-log";
import {
  pendingRemovals,
  restoringAttachments as listRestoring,
  type PendingRemoval,
} from "$lib/commands/removalJournal";

export const restoringAttachments = new SvelteMap<string, string>();

export const unfinishedRemovals = $state<{
  list: PendingRemoval[];
  asking: boolean;
  chosen: string | null;
}>({
  list: [],
  asking: true,
  chosen: null,
});

export function askToFinishRemoval(vaultSpaceId: string | null = null) {
  unfinishedRemovals.chosen = vaultSpaceId;
  unfinishedRemovals.asking = true;
}

export function finishRemovalLater() {
  unfinishedRemovals.asking = false;
}

export function removalAsked(): PendingRemoval | undefined {
  const { list, chosen } = unfinishedRemovals;
  return list.find(removal => removal.vaultSpaceId === chosen) ?? list[0];
}

export async function refreshRestoring(): Promise<void> {
  const [removals, waiting] = await Promise.all([
    pendingRemovals(),
    listRestoring(),
  ]);
  unfinishedRemovals.list = removals;
  restoringAttachments.clear();
  for (const { attachmentId, vaultSpaceId } of waiting)
    restoringAttachments.set(attachmentId, vaultSpaceId);
}

export async function refreshRestoringQuietly(): Promise<void> {
  try {
    await refreshRestoring();
  } catch (error) {
    void warn(
      `[restoring] couldn't read unfinished removals: ${String(error)}`,
    );
  }
}

export const STILL_RESTORING = "Still being restored";

export function stillRestoring(attachmentId: string | null | undefined) {
  return !!attachmentId && restoringAttachments.has(attachmentId);
}

export const deletedRecovery = $state<{
  offers: { vaultSpaceId: string; waiting: number }[];
  asking: boolean;
}>({ offers: [], asking: true });

export function offerRecovery(vaultSpaceId: string, waiting: number) {
  const others = deletedRecovery.offers.filter(
    offer => offer.vaultSpaceId !== vaultSpaceId,
  );
  deletedRecovery.offers =
    waiting > 0 ? [...others, { vaultSpaceId, waiting }] : others;
  if (waiting > 0) deletedRecovery.asking = true;
}

export function recoveryLater() {
  deletedRecovery.asking = false;
}
