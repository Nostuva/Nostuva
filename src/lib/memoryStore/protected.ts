import { invalidate } from "$app/navigation";
import {
  sessionMemoryDetail,
  sessionPatchMemory,
  sessionSpaceView,
  sessionUploadPath,
  uploadProtectedFile,
  type ProtectedPatch,
} from "$lib/commands/protectedSpaces";
import {
  adjusted,
  convertedWhenDue,
  incremented,
  withContinueAsSince,
  withDayNote,
  withKind,
  withMeta,
  type CounterState,
} from "$lib/counters/edits";
import { applyReviewTo } from "$lib/privacy/reviewImport";
import { trashProtectedMemories } from "$lib/trash/protectedActions";
import { forgetSaved, holdUnsaved } from "./protectedRescue";
import { protectedSeenStore } from "./protectedSeen";
import { bodyForSeal } from "./sealedBody";
import {
  protectedFiles,
  protectedLinks,
  protectedMedia,
  type ProtectedPageContext,
} from "./protectedPages";
import { tagKey } from "$lib/utils/tagName";
import { protectedAllows } from "./decisions";
import type {
  CounterEntry,
  CounterMeta,
  ProtectedAttachment,
  ProtectedCounter,
  ProtectedCounterEntry,
  ProtectedMemoryDetail,
  ProtectedTagDescriptor,
  ProtectedUpload,
  UpdateMemoryInput,
} from "$types";
import type { EmbeddedFile, MemoryStore } from "./types";

export interface ProtectedMemorySource {
  spaceId: string;
  epoch: number;
  detail: () => ProtectedMemoryDetail;
}

function counterStateOf(detail: ProtectedMemoryDetail): CounterState | null {
  const { card } = detail;
  if (!card.counter) return null;
  return {
    meta: { memory_id: card.id, ...card.counter } as CounterMeta,
    entries: card.counter_entries.map(entry => ({
      memory_id: card.id,
      ...entry,
    })),
  };
}

function sealedCounter(meta: CounterMeta): ProtectedCounter {
  const { memory_id: _memoryId, ...counter } = meta;
  return counter;
}

function sealedEntries(entries: CounterEntry[]): ProtectedCounterEntry[] {
  return entries.map(({ memory_id: _memoryId, ...entry }) => entry);
}

export function createProtectedMemoryStore(
  source: ProtectedMemorySource,
): MemoryStore {
  const { spaceId, epoch } = source;
  const home = `/vault/${spaceId}`;
  const knownFiles = new Map<string, ProtectedAttachment>();
  let counterState: CounterState | null = null;
  let counterStamp = -1;
  let queue: Promise<unknown> = Promise.resolve();
  const heads = new Map<string, string[]>();
  let tagsOfSpace: Promise<ProtectedTagDescriptor[]> | null = null;

  function spaceTags(): Promise<ProtectedTagDescriptor[]> {
    tagsOfSpace ??= sessionSpaceView(spaceId, epoch).then(
      view => view.tags,
      () => {
        tagsOfSpace = null;
        return [];
      },
    );
    return tagsOfSpace;
  }

  function headsOf(memoryId: string) {
    const detail = source.detail();
    return (
      heads.get(memoryId) ??
      (detail.card.id === memoryId ? detail.head_ids : undefined)
    );
  }

  function files(): ProtectedAttachment[] {
    for (const file of source.detail().card.attachments)
      knownFiles.set(file.id, file);
    return [...knownFiles.values()];
  }

  function serial<T>(work: () => Promise<T>): Promise<T> {
    const next = queue.then(work, work);
    queue = next.catch(() => {});
    return next;
  }

  async function patch(
    memoryId: string,
    changes: ProtectedPatch,
    upload?: ProtectedUpload,
  ) {
    const written = await sessionPatchMemory(
      spaceId,
      epoch,
      memoryId,
      changes,
      upload ? [upload] : undefined,
    );
    if (written.headIds) heads.set(memoryId, written.headIds);
    return written;
  }

  async function refresh(memoryId: string) {
    await invalidate(`vault:memory:${memoryId}`);
  }

  function currentCounter(): CounterState {
    const detail = source.detail();
    const fromPage = counterStateOf(detail);
    if (!fromPage) throw new Error("This memory isn't a counter");
    if (!counterState || fromPage.meta.updated_at >= counterStamp) {
      counterState = fromPage;
      counterStamp = fromPage.meta.updated_at;
    }
    return counterState;
  }

  function counterEdit(
    memoryId: string,
    edit: (state: CounterState) => CounterState | null,
  ) {
    return serial(async () => {
      const before = currentCounter();
      const after = edit(before);
      if (!after || after === before) return;
      await patch(memoryId, {
        counter: sealedCounter(after.meta),
        counterEntries: sealedEntries(after.entries),
      });
      counterState = after;
      counterStamp = after.meta.updated_at;
      await refresh(memoryId);
    });
  }

  async function sealedChanges(changes: UpdateMemoryInput) {
    const sealed: ProtectedPatch = {};
    if (changes.title !== undefined) sealed.title = changes.title ?? null;
    if (changes.description !== undefined)
      sealed.description = changes.description ?? null;
    if (changes.body !== undefined)
      sealed.body = changes.body ? bodyForSeal(changes.body, files()) : null;
    return sealed;
  }

  async function adoptFile(
    memoryId: string,
    contentHash: string | undefined,
  ): Promise<ProtectedAttachment> {
    const detail = await sessionMemoryDetail(spaceId, memoryId, epoch);
    for (const file of detail.card.attachments) knownFiles.set(file.id, file);
    const found = detail.card.attachments.find(
      file => file.content_hash === contentHash,
    );
    if (!found) throw new Error("The file was sealed but can't be shown yet");
    return found;
  }

  const pages: ProtectedPageContext = {
    spaceId,
    epoch,
    detail: source.detail,
    serial,
    patch,
    refresh,
  };

  return {
    sealed: true,
    home,
    media: protectedMedia(pages),
    links: protectedLinks(pages),
    files: protectedFiles(pages),
    saveTiming: { debounceMs: 3000, maxDirtyMs: 20000 },
    writer: {
      write(memoryId, changes) {
        return serial(async () => {
          const sealed = await sealedChanges(changes);
          if (Object.keys(sealed).length === 0) return;
          try {
            await patch(memoryId, sealed);
          } catch (error) {
            holdUnsaved(spaceId, memoryId, sealed, headsOf(memoryId));
            throw error;
          }
          forgetSaved(spaceId, memoryId, sealed);
        });
      },
    },
    tags: {
      attach(memoryId, tagNames, placement = "row") {
        return serial(async () => {
          if (tagNames.length === 0) return;
          await patch(memoryId, { tags: { add: tagNames, placement } });
          await refresh(memoryId);
        });
      },
      detach(memoryId, tagNames, placement = "row") {
        return serial(async () => {
          if (tagNames.length === 0) return;
          await patch(memoryId, { tags: { remove: tagNames, placement } });
          await refresh(memoryId);
        });
      },
      removeFromRow(memoryId, tag) {
        return serial(async () => {
          const written = await patch(memoryId, {
            tags: { remove: [tag], placement: "row" },
          });
          await refresh(memoryId);
          return { explicit: (written.removedExplicit ?? []).length > 0 };
        });
      },
      async suggest(prefix, limit) {
        const wanted = tagKey(prefix);
        return (await spaceTags())
          .filter(tag => tag.tag_key.startsWith(wanted))
          .slice(0, limit)
          .map(tag => tag.tag_name);
      },
      async color(tagName) {
        const key = tagKey(tagName);
        const found = (await spaceTags()).find(tag => tag.tag_key === key);
        return found?.color ?? null;
      },
    },
    allows: protectedAllows,
    counters: {
      increment: memoryId => counterEdit(memoryId, state => incremented(state)),
      adjustDay: (memoryId, date, delta) =>
        counterEdit(memoryId, state => adjusted(state, date, delta)),
      setDayNote: (memoryId, date, note) =>
        counterEdit(memoryId, state => withDayNote(state, date, note)),
      updateMeta: (memoryId, metaPatch) =>
        counterEdit(memoryId, state => withMeta(state, metaPatch)),
      setKind: (memoryId, kind) =>
        counterEdit(memoryId, state => withKind(state, kind)),
      setContinueAsSince: (memoryId, enabled) =>
        counterEdit(memoryId, state => {
          const switched = withContinueAsSince(state, enabled);
          return convertedWhenDue(switched) ?? switched;
        }),
      convertDue: memoryId =>
        counterEdit(memoryId, state => convertedWhenDue(state)),
    },
    refresh,
    setPinned(memoryId, pinned) {
      return serial(async () => {
        await patch(memoryId, { isPinned: pinned });
        await refresh(memoryId);
      });
    },
    setDate(memoryId, ms) {
      return serial(async () => {
        await patch(memoryId, { dateAt: ms });
        await refresh(memoryId);
      });
    },
    async embedFile(memoryId, embedSource, review): Promise<EmbeddedFile> {
      if (!memoryId) throw new Error("A protected file needs its memory");
      const upload =
        embedSource instanceof File
          ? await uploadProtectedFile(
              spaceId,
              epoch,
              (await applyReviewTo(review, [embedSource]))[0],
            )
          : await sessionUploadPath(
              spaceId,
              epoch,
              embedSource.path,
              review.choice,
            );
      await serial(() => patch(memoryId, {}, upload));
      const file = await adoptFile(memoryId, upload.contentHash);
      return {
        attachmentId: file.id,
        mimeType: file.mime_type,
        byteSize: file.byte_size,
      };
    },
    async trash(memoryId) {
      await serial(() => trashProtectedMemories(spaceId, epoch, [memoryId]));
    },
    seenStore: protectedSeenStore,
    markPicker(input, memoryId) {
      input.dataset.protectedSpaceId = spaceId;
      if (memoryId) input.dataset.protectedMemoryId = memoryId;
    },
  };
}
