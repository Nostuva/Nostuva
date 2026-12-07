import { invalidate } from "$app/navigation";
import {
  askToFinishRemoval,
  refreshRestoringQuietly,
} from "$lib/runes/restoring.svelte";
import { listSpaces, resolveLockedSpacesByPassword } from "$lib/db";
import {
  cancelProtectedUploads,
  sessionMoveToLockedSpace,
  sessionPatchMemory,
  sessionPatchSpaceProfile,
  sessionPreviewSpaceQuery,
  sessionDeletePreview,
  sessionDeleteProtectedSpace,
  sessionRemoveProtection,
  sessionSaveSpaceQuery,
  sessionUnlockedSpaces,
  uploadProtectedFile,
  type ProtectedCoverEdit,
} from "$lib/commands/protectedSpaces";
import { sessionSpaceMemoryIds, sessionSpaces } from "$lib/runes/spaces.svelte";
import {
  moveProtectedMemoriesBetween,
  moveProtectedMemoriesOut,
  refreshProtectedViews,
  trashProtectedMemories,
} from "$lib/trash/protectedActions";
import { tagKey } from "$lib/utils/tagName";
import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { memoryOfProtectedCard } from "$lib/utils/protectedMemory";
import type { SpaceDetail, ProtectedSpaceView } from "$lib/types";
import { protectedAllows } from "./decisions";
import { importProtectedMemories } from "./protectedCreate";
import {
  refuseSpaceAction,
  type SpaceDestination,
  type SpaceStore,
} from "./spaceStore";

export function vaultSpaceDetail(vault: ProtectedSpaceView): SpaceDetail {
  return {
    ...vault,
    query_string: vault.query_string ?? "",
    is_automatic: Number(!!vault.query_string),
    backdrop: vault.backdrop ?? undefined,
    image_attachment_id: vault.image_media_id,
    memory_count: vault.memories.length,
    memories: vault.memories.map(memoryOfProtectedCard),
  };
}

export function vaultTagPool(vault: ProtectedSpaceView, prefix: string) {
  const key = tagKey(prefix);
  return (vault.tags ?? [])
    .filter(tag => tag.tag_key.startsWith(key))
    .map(tag => ({
      key: tag.tag_key,
      name: tag.tag_name,
      added_by: "user" as const,
      count: 0,
    }));
}

export function createVaultSpaceStore(
  spaceId: string,
  epoch: number,
): SpaceStore {
  return {
    sealed: true,
    allows: protectedAllows,
    async pin(id, pinned) {
      await sessionPatchMemory(spaceId, epoch, id, { isPinned: pinned });
      await invalidate("vault:space");
    },
    trash: ids => trashProtectedMemories(spaceId, epoch, ids),
    remove: refuseSpaceAction,
    create: refuseSpaceAction,
    async destinations() {
      const [plain, unlocked] = await Promise.all([
        listSpaces(),
        sessionUnlockedSpaces(),
      ]);
      return [
        { id: "", slug: "", name: "Library", icon: null, kind: "library" },
        ...plain.map((space): SpaceDestination => ({
          ...space,
          kind: "plain",
        })),
        ...unlocked
          .filter(
            space =>
              space.space_id !== spaceId && sessionSpaces.has(space.space_id),
          )
          .map((space): SpaceDestination => ({
            ...space,
            id: space.space_id,
            kind: "unlocked",
          })),
      ];
    },
    async lockedDestinations(password) {
      return (await resolveLockedSpacesByPassword(password))
        .filter(space => space.id !== spaceId)
        .map(space => ({ ...space, kind: "locked" }));
    },
    async place(target, ids, password) {
      if (target.kind === "locked") {
        if (!password) throw new Error("Password is required");
        await sessionMoveToLockedSpace(
          spaceId,
          epoch,
          target.id,
          password,
          ids,
        );
        await refreshProtectedViews();
      } else if (target.kind === "unlocked" && target.epoch !== undefined) {
        await moveProtectedMemoriesBetween(
          spaceId,
          epoch,
          target.id,
          target.epoch,
          ids,
        );
      } else if (target.kind === "plain" || target.kind === "library") {
        await moveProtectedMemoriesOut(
          spaceId,
          epoch,
          ids,
          target.kind === "plain" ? target.id : undefined,
        );
      }
    },
    setBackdrop: refuseSpaceAction,
    importFiles: (_id, sources) =>
      importProtectedMemories(spaceId, epoch, sources),
    async patchProfile(_id, { cover, ...edit }) {
      const upload =
        cover && typeof cover !== "string"
          ? await uploadProtectedFile(spaceId, epoch, cover)
          : undefined;
      let nextCover: ProtectedCoverEdit | undefined;
      if (upload) nextCover = { kind: "upload", uploadId: upload.uploadId };
      else if (typeof cover === "string")
        nextCover = { kind: "existing", mediaId: cover };
      else if (cover === null) nextCover = { kind: "remove" };
      try {
        await sessionPatchSpaceProfile(
          spaceId,
          epoch,
          nextCover ? { ...edit, cover: nextCover } : edit,
        );
      } catch (error) {
        if (upload) await cancelProtectedUploads(spaceId, epoch, [upload]);
        throw error;
      }
      return true;
    },
    async refreshProfile() {
      await invalidate("vault:space");
    },
    async coverImage(id) {
      return attachmentUrl(id);
    },
    async previewQuery(_id, query) {
      const result = await sessionPreviewSpaceQuery(spaceId, epoch, query);
      return {
        ...result,
        memories: result.memories.map(memoryOfProtectedCard),
      };
    },
    saveQuery: (_id, query) => sessionSaveSpaceQuery(spaceId, epoch, query),
    async removed() {
      return [];
    },
    async removeProtection(password) {
      const removed = await sessionRemoveProtection(spaceId, epoch, password);
      sessionSpaces.delete(spaceId);
      sessionSpaceMemoryIds.delete(spaceId);
      await Promise.all([invalidate("spaces:list"), refreshRestoringQuietly()]);
      if (removed.pending > 0 || !removed.finished) askToFinishRemoval();
      return removed.slug;
    },
    deletePreview: () => sessionDeletePreview(spaceId, epoch),
    async deleteProtected(password, confirmation) {
      await sessionDeleteProtectedSpace(spaceId, epoch, password, confirmation);
      sessionSpaces.delete(spaceId);
      sessionSpaceMemoryIds.delete(spaceId);
      await Promise.all([
        invalidate("spaces:list"),
        invalidate("memories:list"),
        refreshRestoringQuietly(),
      ]);
    },
  };
}
