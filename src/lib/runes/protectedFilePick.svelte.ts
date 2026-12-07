import { warn } from "@tauri-apps/plugin-log";
import { goto } from "$app/navigation";
import {
  discardProtectedUnlock,
  sessionMemoryDetail,
  sessionRelockSpace,
  unlockSpace,
} from "$lib/commands/protectedSpaces";
import { sessionSpaces } from "$lib/runes/spaces.svelte";
import { notice } from "$lib/runes/activity.svelte";
import type { ProtectedDocumentPick } from "$lib/utils/androidDocuments";

interface PendingPick extends ProtectedDocumentPick {
  locking: Promise<void>;
  epoch?: number;
}

function createProtectedFilePick() {
  let pending = $state.raw<PendingPick | null>(null);

  function dismiss() {
    pending = null;
  }

  function failed() {
    dismiss();
    notice.error(
      "Files weren't added",
      "The document provider didn't return a usable selection.",
    );
  }

  function remember(pick: ProtectedDocumentPick) {
    sessionSpaces.delete(pick.spaceId);
    const locking = sessionRelockSpace(pick.spaceId).then(() => goto("/"));
    pending = { ...pick, locking };
    void pending.locking.catch(() => {});
  }

  async function resume(password: string) {
    const selected = pending;
    if (!selected) return;
    try {
      await selected.locking;
    } catch {
      throw new Error(
        "Couldn't prepare the file import. Cancel and choose the files again.",
      );
    }
    if (pending !== selected) return;
    const session = await unlockSpace(selected.spaceId, password).catch(
      error => {
        void warn(`Protected file resume unlock failed: ${String(error)}`);
        throw new Error("Password not recognised. Try again.");
      },
    );
    if (pending !== selected) {
      await discardProtectedUnlock(selected.spaceId, session.epoch);
      return;
    }
    try {
      if (selected.memoryId) {
        const detail = await sessionMemoryDetail(
          selected.spaceId,
          selected.memoryId,
          session.epoch,
        );
        const heads = detail.head_ids?.toSorted().join(",");
        if (selected.heads !== undefined && heads !== selected.heads)
          throw new Error(
            "This memory changed. Cancel and reopen it before adding files.",
          );
      }
      if (pending !== selected) {
        await discardProtectedUnlock(selected.spaceId, session.epoch);
        return;
      }
      sessionSpaces.set(session.space_id, session.slug);
      pending = { ...selected, epoch: session.epoch };
      await goto(
        `/vault/${selected.spaceId}${selected.memoryId ? `/${selected.memoryId}` : ""}`,
      );
    } catch (error) {
      sessionSpaces.delete(selected.spaceId);
      await discardProtectedUnlock(selected.spaceId, session.epoch);
      if (pending?.files === selected.files) pending = selected;
      throw error instanceof Error
        ? error
        : new Error(
            "Couldn't reopen this memory. Cancel and check it before adding files.",
          );
    }
  }

  function take(
    spaceId: string,
    epoch: number,
    memoryId?: string,
    heads?: string,
    purpose?: "cover",
  ) {
    if (
      !pending ||
      pending.spaceId !== spaceId ||
      pending.memoryId !== memoryId ||
      pending.purpose !== purpose
    )
      return null;
    if (pending.epoch === undefined) return null;
    if (
      pending.epoch !== epoch ||
      (memoryId && pending.heads !== undefined && pending.heads !== heads)
    ) {
      pending = null;
      notice.error(
        "Files weren't added",
        "The space or memory changed. Unlock it and choose the files again.",
      );
      return null;
    }
    const files = pending.files;
    pending = null;
    return files;
  }

  return {
    get pending() {
      return pending;
    },
    remember,
    resume,
    take,
    dismiss,
    failed,
  };
}

export const protectedFilePick = createProtectedFilePick();
