import type { AutomaticSpaceQuery, SpaceQueryPreview } from "./automaticSpaces";
import { copyBytesBase64, type SavedCopy } from "./saveCopy";
import { invoke } from "@tauri-apps/api/core";
import { pickedDocument } from "$lib/utils/androidDocuments";
import { activity } from "$lib/runes/activity.svelte";
import type {
  ProtectedAggregate,
  ProtectedCounter,
  ProtectedCounterEntry,
  ProtectedMemoryDetail,
  ProtectedMemoryCard,
  ProtectedMovedMemory,
  ProtectedNewMemory,
  ProtectedSearchHit,
  ProtectedSessionSummary,
  ProtectedSpaceView,
  ProtectedTrashedMemory,
  ProtectedUpload,
  ProtectedWriteResult,
} from "$lib/types";
import { wipeProtectedMedia } from "$lib/utils/protectedMedia";
import { voiceRecorder } from "$lib/runes/voiceRecorder.svelte";
import { flushProtectedEdits } from "$lib/utils/protectedFlush";

export function verifyLockedPassword(
  password: string,
): Promise<ProtectedSessionSummary | null> {
  return invoke("verify_locked_password", { password });
}

export function unlockSpace(
  spaceId: string,
  password: string,
): Promise<ProtectedSessionSummary> {
  return invoke("unlock_space", { spaceId, password });
}

export async function sessionRelockSpace(
  spaceId: string,
  options?: { alreadyFlushed?: boolean },
): Promise<void> {
  if (!options?.alreadyFlushed) await flushProtectedEdits([spaceId]);
  wipeProtectedMedia(spaceId);
  voiceRecorder.forgetSealed(spaceId);
  await invoke("session_relock_space", { spaceId });
}

export async function sessionRelockAll(): Promise<number> {
  await flushProtectedEdits();
  wipeProtectedMedia();
  voiceRecorder.forgetSealed();
  return invoke("session_relock_all");
}

export interface RemovedProtection {
  spaceId: string;
  slug: string;
  pending: number;
  finished: boolean;
}

export async function sessionRemoveProtection(
  spaceId: string,
  epoch: number,
  password: string,
): Promise<RemovedProtection> {
  if (!(await flushProtectedEdits([spaceId])))
    throw new Error(
      "An edit in this space isn't saved yet. Nothing was changed. Try again in a moment.",
    );
  const removed = await invoke<RemovedProtection>("session_remove_protection", {
    spaceId,
    epoch,
    password,
  });
  wipeProtectedMedia();
  voiceRecorder.forgetSealed(spaceId);
  return removed;
}

export interface DeletePreview {
  confirmation: string;
  live: number;
  trashed: number;
}

export function sessionDeletePreview(
  spaceId: string,
  epoch: number,
): Promise<DeletePreview> {
  return invoke("session_delete_preview", { spaceId, epoch });
}

export async function sessionDeleteProtectedSpace(
  spaceId: string,
  epoch: number,
  password: string,
  confirmation: string,
): Promise<void> {
  if (!(await flushProtectedEdits([spaceId])))
    throw new Error(
      "An edit in this space isn't saved yet. Nothing was deleted. Try again in a moment.",
    );
  await invoke("session_delete_protected_space", {
    spaceId,
    epoch,
    password,
    confirmation,
  });
  wipeProtectedMedia();
  voiceRecorder.forgetSealed(spaceId);
}

export function discardProtectedUnlock(
  spaceId: string,
  epoch: number,
): Promise<void> {
  return invoke("session_relock_space", { spaceId, epoch });
}

export function sessionUnlockedSpaces(): Promise<ProtectedSessionSummary[]> {
  return invoke("session_unlocked_spaces");
}

export function sessionSpaceView(
  spaceId: string,
  epoch?: number,
): Promise<ProtectedSpaceView> {
  return invoke("session_space_view", { spaceId, epoch });
}

export type ProtectedCoverEdit =
  | { kind: "remove" }
  | { kind: "existing"; mediaId: string }
  | { kind: "upload"; uploadId: string };

export function sessionPatchSpaceProfile(
  spaceId: string,
  epoch: number,
  patch: {
    name?: string;
    icon?: string;
    backdrop?: string;
    cover?: ProtectedCoverEdit;
  },
): Promise<void> {
  return invoke("session_patch_space_profile", { spaceId, epoch, patch });
}

export interface ProtectedIgnoredFilter {
  text: string;
  reason: string;
}

export interface ProtectedSearchResult {
  hits: ProtectedSearchHit[];
  ignored: ProtectedIgnoredFilter[];
}

export function sessionSearch(
  spaceId: string,
  query: string,
  epoch?: number,
): Promise<ProtectedSearchResult> {
  return invoke("session_search", { spaceId, query, epoch });
}

export function sessionMemoryDetail(
  spaceId: string,
  memoryId: string,
  epoch?: number,
): Promise<ProtectedMemoryDetail> {
  return invoke("session_memory_detail", { spaceId, memoryId, epoch });
}

const UPLOAD_CHUNK_BYTES = 1024 * 1024;

export async function uploadProtectedFile(
  spaceId: string,
  epoch: number,
  file: File,
  onProgress?: (sentBytes: number) => void,
  { signal, batch = false }: { signal?: AbortSignal; batch?: boolean } = {},
): Promise<ProtectedUpload> {
  signal?.throwIfAborted();
  const document = pickedDocument(file);
  if (document) {
    const workId = `import:protected:${crypto.randomUUID()}`;
    if (!batch)
      activity.startWork(workId, "import", "Adding a protected file", null);
    try {
      return await invoke<ProtectedUpload>("session_upload_document", {
        spaceId,
        epoch,
        uri: document.uri,
        name: file.name,
        mimeType: file.type || document.mimeType || "application/octet-stream",
      });
    } finally {
      if (!batch) activity.finishWork(workId);
    }
  }
  const uploadId = await invoke<string>("session_upload_begin", {
    spaceId,
    epoch,
    name: file.name,
    mimeType: file.type || "application/octet-stream",
    size: file.size,
  });
  const workId = `import:protected:${uploadId}`;
  if (!batch)
    activity.startWork(workId, "import", "Adding a protected file", 0);
  try {
    for (let offset = 0; offset < file.size; offset += UPLOAD_CHUNK_BYTES) {
      signal?.throwIfAborted();
      const chunk = await file
        .slice(offset, offset + UPLOAD_CHUNK_BYTES)
        .arrayBuffer();
      signal?.throwIfAborted();
      await invoke("session_upload_chunk", new Uint8Array(chunk), {
        headers: {
          "x-space-id": spaceId,
          "x-epoch": String(epoch),
          "x-upload-id": uploadId,
        },
      });
      onProgress?.(Math.min(offset + UPLOAD_CHUNK_BYTES, file.size));
      if (!batch)
        activity.startWork(
          workId,
          "import",
          "Adding a protected file",
          file.size
            ? Math.min(1, (offset + UPLOAD_CHUNK_BYTES) / file.size)
            : null,
        );
    }
    signal?.throwIfAborted();
    const receipt = await invoke<ProtectedUpload>("session_upload_finish", {
      spaceId,
      epoch,
      uploadId,
    });
    return { uploadId, contentHash: receipt.contentHash };
  } catch (error) {
    await invoke("session_upload_cancel", { spaceId, epoch, uploadId }).catch(
      () => {},
    );
    throw error;
  } finally {
    if (!batch) activity.finishWork(workId);
  }
}

export function cancelProtectedUploads(
  spaceId: string,
  epoch: number,
  uploads: ProtectedUpload[],
): Promise<unknown> {
  return Promise.allSettled(
    uploads.map(({ uploadId }) =>
      invoke("session_upload_cancel", { spaceId, epoch, uploadId }),
    ),
  );
}

export function sessionCollectGarbage(
  spaceId: string,
  epoch?: number,
): Promise<{ removedVersions: number; removedFiles: number }> {
  return invoke("session_collect_garbage", { spaceId, epoch });
}

export function sessionCreateMemory(
  spaceId: string,
  epoch: number,
  input: ProtectedNewMemory,
): Promise<ProtectedWriteResult> {
  return invoke("session_create_memory", { spaceId, epoch, input });
}

export function sessionSaveMemory(
  spaceId: string,
  epoch: number,
  aggregate: ProtectedAggregate,
  addFiles: ProtectedUpload[] = [],
  tagNames: string[] = [],
): Promise<ProtectedWriteResult> {
  return invoke("session_save_memory", {
    spaceId,
    epoch,
    aggregate,
    addFiles,
    tagNames,
  });
}

export interface ProtectedPatch {
  title?: string | null;
  body?: string | null;
  description?: string | null;
  isPinned?: boolean;
  dateAt?: number | null;
  tags?: { add?: string[]; remove?: string[]; placement?: "row" | "chip" };
  counter?: ProtectedCounter;
  counterEntries?: ProtectedCounterEntry[];
  sourceUrl?: string;
}

export function sessionPatchMemory(
  spaceId: string,
  epoch: number,
  memoryId: string,
  patch: ProtectedPatch,
  addFiles?: ProtectedUpload[],
  expectedHeads?: string[],
): Promise<ProtectedWriteResult> {
  return invoke("session_patch_memory", {
    spaceId,
    epoch,
    memoryId,
    patch,
    addFiles,
    expectedHeads,
  });
}

export function sessionUploadPath(
  spaceId: string,
  epoch: number,
  path: string,
  locationChoice?: string,
): Promise<ProtectedUpload> {
  return invoke("session_upload_path", {
    spaceId,
    epoch,
    path,
    locationChoice,
  });
}

export function sessionTrashMemories(
  spaceId: string,
  epoch: number,
  memoryIds: string[],
): Promise<ProtectedWriteResult> {
  return invoke("session_trash_memories", { spaceId, epoch, memoryIds });
}

export function sessionRestoreMemories(
  spaceId: string,
  epoch: number,
  memoryIds: string[],
): Promise<ProtectedWriteResult> {
  return invoke("session_restore_memories", { spaceId, epoch, memoryIds });
}

export function sessionDeleteTrashed(
  spaceId: string,
  epoch: number,
  memoryIds: string[],
): Promise<ProtectedWriteResult> {
  return invoke("session_delete_trashed", { spaceId, epoch, memoryIds });
}

export function sessionTrashList(
  spaceId: string,
  epoch?: number,
): Promise<ProtectedTrashedMemory[]> {
  return invoke("session_trash_list", { spaceId, epoch });
}

export interface StoredPoster {
  thumbnailId: string;
  stored: boolean;
}

export function sessionMediaUrl(
  spaceId: string,
  mediaId: string,
  epoch?: number,
): Promise<string> {
  return invoke("session_media_url", { spaceId, mediaId, epoch });
}

export function sessionSetPoster(
  spaceId: string,
  epoch: number,
  memoryId: string,
  contentHash: string,
  bytesBase64: string,
): Promise<StoredPoster> {
  return invoke("session_set_poster", {
    spaceId,
    epoch,
    memoryId,
    contentHash,
    bytesBase64,
  });
}

export function sessionMoveIn(
  spaceId: string,
  epoch: number,
  memoryIds: string[],
): Promise<void> {
  return invoke("session_move_in", { spaceId, epoch, memoryIds });
}

export function sessionMoveOut(
  spaceId: string,
  epoch: number,
  memoryIds: string[],
  destinationSpaceId?: string,
): Promise<ProtectedMovedMemory[]> {
  return invoke("session_move_out", {
    spaceId,
    epoch,
    memoryIds,
    destinationSpaceId,
  });
}

export function sessionMoveToSpace(
  fromSpaceId: string,
  fromEpoch: number,
  toSpaceId: string,
  toEpoch: number,
  memoryIds: string[],
): Promise<ProtectedMovedMemory[]> {
  return invoke("session_move_to_space", {
    fromSpaceId,
    fromEpoch,
    toSpaceId,
    toEpoch,
    memoryIds,
  });
}

export interface ProtectedAutomaticReview {
  automatic: boolean;
  joined: string[];
  mismatches: { memory_id: string; title: string }[];
}

export function sessionOpenAutomaticSpace(
  spaceId: string,
  epoch: number,
): Promise<ProtectedAutomaticReview> {
  return invoke("session_open_automatic_space", { spaceId, epoch });
}

export function sessionAutomaticSpaceReview(
  spaceId: string,
  epoch: number,
): Promise<ProtectedAutomaticReview> {
  return invoke("session_automatic_space_review", { spaceId, epoch });
}

export function sessionKeepAutomaticMember(
  spaceId: string,
  epoch: number,
  memoryId: string,
): Promise<void> {
  return invoke("session_keep_automatic_member", { spaceId, epoch, memoryId });
}

export function sessionMoveToLockedSpace(
  fromSpaceId: string,
  fromEpoch: number,
  toSpaceId: string,
  password: string,
  memoryIds: string[],
): Promise<ProtectedMovedMemory[]> {
  return invoke("session_move_to_locked_space", {
    fromSpaceId,
    fromEpoch,
    toSpaceId,
    password,
    memoryIds,
  });
}

type VaultQueryPreview = Omit<SpaceQueryPreview, "memories"> & {
  memories: ProtectedMemoryCard[];
};

export function sessionPreviewSpaceQuery(
  spaceId: string,
  epoch: number,
  query: AutomaticSpaceQuery,
): Promise<VaultQueryPreview> {
  return invoke("session_preview_space_query", { spaceId, epoch, query });
}

export function sessionSaveSpaceQuery(
  spaceId: string,
  epoch: number,
  query: AutomaticSpaceQuery,
): Promise<void> {
  return invoke("session_save_space_query", { spaceId, epoch, query });
}

export function sessionSaveCopy(
  spaceId: string,
  mediaId: string,
  epoch: number,
): Promise<SavedCopy | null> {
  return invoke("session_save_copy", { spaceId, mediaId, epoch });
}

export function sessionSaveExport(
  spaceId: string,
  epoch: number,
  bytes: Uint8Array,
): Promise<SavedCopy | null> {
  return invoke(
    "session_save_export",
    { bytesBase64: copyBytesBase64(bytes) },
    {
      headers: { "x-space-id": spaceId, "x-epoch": String(epoch) },
    },
  );
}
