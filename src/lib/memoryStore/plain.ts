import { goto, invalidate } from "$app/navigation";
import { warn } from "@tauri-apps/plugin-log";
import {
  addMemoriesToLockedSpace,
  addMemoriesToSpace,
  createSpace,
  listSpaces,
  resolveLockedSpacesByPassword,
  updateMemory,
  updateSpaceMeta,
  updateSpaceVisuals,
} from "$lib/db";
import { getSpaceSummaryById } from "$lib/db/spaces/methods";
import { fieldThumbnail } from "$lib/components/Field/thumbnails";
import {
  listRemovedSpaceMemories,
  previewSpaceQuery,
  updateSpaceQuery,
} from "$lib/commands/automaticSpaces";
import { setSpaceBackdrop } from "$lib/commands/spaces";
import { removeFromSpace } from "$lib/spaces/actions";
import type { SpaceProfileEdit, SpaceStore } from "./spaceStore";
import {
  adjustCounterDayCount,
  incrementCounter,
  setCounterDayNote,
  updateCounterMeta,
} from "$lib/db/counters";
import {
  attachTags,
  detachTags,
  getTagMeta,
  listTagsByPrefix,
  removeTagFromRow,
} from "$lib/db/tags";
import {
  convertDueCountersNow,
  setCounterContinueAsSince,
  setCounterKind,
} from "$lib/commands/counters";
import {
  ingestFile,
  ingestFiles,
  ingestPath,
  ingestPaths,
  ingestReviewedFile,
  linkMemoryAttachment,
} from "$lib/commands/ingest";
import { setMemoryDate } from "$lib/commands/memories";
import {
  getLinkMemory,
  requestLinkCapture,
  updateLinkMemory,
} from "$lib/commands/links";
import { openAttachmentInSystemPlayer } from "$lib/commands/openAttachment";
import {
  attachmentMediaDetails,
  removeAttachmentMetadata,
  revealAttachment,
  shareAttachment,
} from "$lib/commands/mediaDetails";
import { saveAttachmentCopy, saveFileCopy } from "$lib/commands/saveCopy";
import { loadVoicePlayback } from "$lib/utils/attachmentUrl";
import { heldAttachmentUrl } from "$lib/utils/sealedAttachment";
import { bindDetailVideoSource } from "$lib/utils/videoSource";
import { syncMemoryTasks } from "$lib/commands/schedules";
import { moveMemoriesToTrash } from "$lib/trash/actions";
import { browserSeenStore } from "$lib/scene/room/seen";
import { setMemoryPinAndRefresh } from "$lib/utils/memoryPin";
import { refreshMemoryRow } from "$lib/utils/memoryRows.svelte";
import { trackMemoryWrite } from "$lib/utils/memoryWrites";
import type { MemoryStore, MemoryWriter } from "./types";

function touchesTasks(body: string | undefined) {
  return body?.includes('"taskItem"') === true;
}

const plainWriter: MemoryWriter = {
  async write(memoryId, changes, previousBody) {
    await trackMemoryWrite(
      (async () => {
        await updateMemory(memoryId, changes);
        await refreshMemoryRow(memoryId);
      })(),
    );
    if (
      changes.body !== undefined &&
      (touchesTasks(changes.body ?? undefined) || touchesTasks(previousBody))
    ) {
      try {
        await syncMemoryTasks(memoryId);
      } catch (error) {
        const message =
          error instanceof Error ? error.message : "Task sync failed";
        void warn(`Task sync failed [${memoryId}]: ${message}`);
      }
    }
    await invalidate(`memory:${memoryId}`);
  },
};

export const plainMemoryStore: MemoryStore = {
  sealed: false,
  home: "/",
  writer: plainWriter,
  saveTiming: { debounceMs: 1000, maxDirtyMs: 5000 },
  tags: {
    attach: attachTags,
    detach: detachTags,
    removeFromRow: removeTagFromRow,
    suggest: listTagsByPrefix,
    async color(tagName) {
      return (await getTagMeta(tagName))?.color ?? null;
    },
  },
  allows: () => true,
  counters: {
    async increment(memoryId) {
      await incrementCounter(memoryId);
    },
    async adjustDay(memoryId, date, delta) {
      await adjustCounterDayCount(memoryId, date, delta);
    },
    setDayNote: setCounterDayNote,
    updateMeta: updateCounterMeta,
    setKind: setCounterKind,
    setContinueAsSince: setCounterContinueAsSince,
    async convertDue() {
      await convertDueCountersNow();
    },
  },
  media: {
    bindVideo: (video, attachment, onError) =>
      bindDetailVideoSource(video, heldAttachmentUrl(attachment), onError),
    audio: loadVoicePlayback,
  },
  links: {
    read: getLinkMemory,
    update: updateLinkMemory,
    capture: requestLinkCapture,
    canFetchDetails: async () => false,
    fetchDetails: async () => null,
  },
  files: {
    saveCopy: saveAttachmentCopy,
    saveExport: saveFileCopy,
    openOutside: openAttachmentInSystemPlayer,
    reveal: revealAttachment,
    share: shareAttachment,
    mediaDetails: attachmentMediaDetails,
    removeMetadata: removeAttachmentMetadata,
  },
  async refresh(memoryId) {
    await invalidate(`memory:${memoryId}`);
  },
  setPinned: setMemoryPinAndRefresh,
  async setDate(memoryId, ms) {
    await setMemoryDate(memoryId, ms);
    await refreshMemoryRow(memoryId);
    await invalidate(`memory:${memoryId}`);
  },
  async embedFile(memoryId, source, review) {
    const result =
      source instanceof File
        ? await ingestFile(source, false, review.choice)
        : await ingestPath(source.path, false, review.choice);
    if (memoryId) await linkMemoryAttachment(memoryId, result.attachment_id);
    return {
      attachmentId: result.attachment_id,
      mimeType: result.mime_type,
      byteSize: result.byte_size,
    };
  },
  async trash(memoryId) {
    await moveMemoriesToTrash([memoryId]);
  },
  seenStore: browserSeenStore,
  markPicker() {},
};

let visualWrites: Promise<unknown> = Promise.resolve();

async function patchPlainSpaceProfile(id: string, edit: SpaceProfileEdit) {
  if (edit.name !== undefined) await updateSpaceMeta(id, edit.name);
  if (edit.backdrop !== undefined) await setSpaceBackdrop(id, edit.backdrop);
  if (edit.icon !== undefined || edit.cover !== undefined) {
    const write = visualWrites.then(async () => {
      const space = await getSpaceSummaryById(id);
      let cover = edit.cover;
      if (cover && typeof cover !== "string") {
        const imported = await ingestReviewedFile(cover, false);
        if (!imported) return false;
        cover = imported.attachment_id;
      }
      await updateSpaceVisuals(
        id,
        edit.icon ?? space.icon ?? "",
        (cover === undefined ? space.image_attachment_id : cover) ?? undefined,
      );
      return true;
    });
    visualWrites = write.catch(() => {});
    return write;
  }
  return true;
}

export const plainSpaceStore: SpaceStore = {
  sealed: false,
  allows: () => true,
  pin: setMemoryPinAndRefresh,
  trash: moveMemoriesToTrash,
  remove: (space, id, onRestored) =>
    removeFromSpace(space.id, id, onRestored, !!space.is_automatic),
  async create(ids) {
    const space = await createSpace({ memory_ids: ids });
    await invalidate("spaces:list");
    await goto(`/spaces/${space.slug}?new=1`);
  },
  async destinations() {
    return (await listSpaces()).map(space => ({ ...space, kind: "plain" }));
  },
  async lockedDestinations(password) {
    return (await resolveLockedSpacesByPassword(password)).map(space => ({
      ...space,
      kind: "locked",
    }));
  },
  async place(target, ids, password) {
    if (target.kind === "locked") {
      if (!password) throw new Error("Password is required");
      await addMemoriesToLockedSpace(target.id, ids, password);
    } else {
      await addMemoriesToSpace(target.id, ids);
    }
  },
  setBackdrop: setSpaceBackdrop,
  async importFiles(spaceId, sources) {
    const added =
      "files" in sources
        ? (
            await ingestFiles({
              files: sources.files,
              createMemory: true,
              spaceId,
            })
          ).successCount
        : await ingestPaths({
            paths: sources.paths,
            createMemory: true,
            spaceId,
          });
    if (added > 0)
      await Promise.all([
        invalidate("space:detail"),
        invalidate("spaces:list"),
      ]);
    return added;
  },
  patchProfile: patchPlainSpaceProfile,
  refreshProfile: () =>
    Promise.all([invalidate("space:detail"), invalidate("spaces:list")]),
  coverImage: fieldThumbnail,
  previewQuery: previewSpaceQuery,
  saveQuery: updateSpaceQuery,
  removed: listRemovedSpaceMemories,
  async removeProtection() {
    throw new Error("This Space isn't protected");
  },
  async deletePreview() {
    throw new Error("This Space isn't protected");
  },
  async deleteProtected() {
    throw new Error("This Space isn't protected");
  },
};
