import { invalidate } from "$app/navigation";
import { error as logError } from "@tauri-apps/plugin-log";
import { appStatus, notice } from "$runes";
import {
  deleteMemoriesPermanently,
  emptyTrash,
  restoreMemories,
  trashMemories,
} from "$lib/commands/trash";
import { trashCopy } from "./copy";

export function refreshMemoryViews(): Promise<unknown> {
  return Promise.all([
    appStatus.refreshTrash(),
    invalidate("trash:list"),
    invalidate("memories:list"),
    invalidate("spaces:list"),
    invalidate("space:detail"),
  ]);
}

export async function moveMemoriesToTrash(ids: string[]): Promise<void> {
  await trashMemories(ids);
  await refreshMemoryViews();
  const moved = [...ids];
  notice.undo(trashCopy.toasts.movedTitle(ids.length), async () => {
    await restoreMemories(moved);
    await refreshMemoryViews();
  });
}

async function attempt(
  description: string,
  failureMessage: string,
  work: () => Promise<void>,
): Promise<boolean> {
  try {
    await work();
    return true;
  } catch (e) {
    void logError(`Failed to ${description}: ${String(e)}`);
    notice.error(failureMessage, String(e), { label: "Retry", run: work });
    return false;
  }
}

export function restoreFromTrash(ids: string[]): Promise<boolean> {
  return attempt(
    "restore memories",
    trashCopy.toasts.restoreFailed,
    async () => {
      const { restored } = await restoreMemories(ids);
      await refreshMemoryViews();
      notice.silent(trashCopy.toasts.restored(restored.length));
    },
  );
}

export function deleteForGood(ids: string[]): Promise<boolean> {
  return attempt(
    "delete memories for good",
    trashCopy.toasts.deleteFailed,
    async () => {
      const { memories } = await deleteMemoriesPermanently(ids);
      await Promise.all([appStatus.refreshTrash(), invalidate("trash:list")]);
      notice.silent(trashCopy.toasts.deletedForGood(memories));
    },
  );
}

export function emptyTrashForGood(): Promise<boolean> {
  return attempt("empty the trash", trashCopy.toasts.emptyFailed, async () => {
    await emptyTrash();
    await Promise.all([appStatus.refreshTrash(), invalidate("trash:list")]);
    notice.silent(trashCopy.toasts.emptied);
  });
}
