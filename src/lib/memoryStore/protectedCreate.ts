import { invalidate } from "$app/navigation";
import {
  cancelProtectedUploads,
  sessionCreateMemory,
  sessionDeleteTrashed,
  sessionMemoryDetail,
  sessionUploadPath,
  sessionTrashMemories,
  uploadProtectedFile,
} from "$lib/commands/protectedSpaces";
import {
  createImportReport,
  showImportProgress,
} from "$lib/commands/importReport";
import {
  applyReviewTo,
  earliestCaptureDate,
  reviewImport,
} from "$lib/privacy/reviewImport";
import { activity } from "$lib/runes/activity.svelte";
import { sessionSpaces } from "$lib/runes/spaces.svelte";
import { onProtectedWipe } from "$lib/utils/protectedMedia";
import { plainTextOfBody } from "$lib/utils/protectedText";
import type { ProtectedUpload } from "$types";

const freshNotes = new Set<string>();

export async function createProtectedNote(
  spaceId: string,
  epoch: number,
): Promise<string> {
  const written = await sessionCreateMemory(spaceId, epoch, { kind: "note" });
  const memoryId = written.memoryIds[0];
  if (!memoryId) throw new Error("The note wasn't sealed");
  freshNotes.add(memoryId);
  await invalidate("vault:space");
  return memoryId;
}

export function isFreshNote(memoryId: string): boolean {
  return freshNotes.has(memoryId);
}

export function isBlankNote(values: {
  title?: string | null;
  body?: string | null;
}): boolean {
  const body = values.body ?? "";
  return (
    !values.title?.trim() &&
    !plainTextOfBody(body).trim() &&
    !/"(taskItem|image|fileAttachment)"/.test(body)
  );
}

export async function dropIfStillEmpty(
  spaceId: string,
  epoch: number,
  memoryId: string,
): Promise<void> {
  if (!freshNotes.delete(memoryId)) return;
  const { card } = await sessionMemoryDetail(spaceId, memoryId, epoch);
  if (!isBlankNote(card) || card.attachments.length > 0) return;
  await sessionTrashMemories(spaceId, epoch, [memoryId]);
  await sessionDeleteTrashed(spaceId, epoch, [memoryId]);
  await invalidate("vault:space");
}

export async function sealFilesAsMemories(
  spaceId: string,
  epoch: number,
  files: File[],
): Promise<number> {
  return importProtectedMemories(spaceId, epoch, { files });
}

export async function importProtectedMemories(
  spaceId: string,
  epoch: number,
  { files = [], paths = [] }: { files?: File[]; paths?: string[] },
): Promise<number> {
  const authorization = sessionSpaces.authorization(spaceId);
  const total = files.length + paths.length;
  if (!authorization || total === 0) return 0;
  const controller = new AbortController();
  const { signal } = controller;
  function active() {
    return (
      !signal.aborted && sessionSpaces.stillAuthorized(spaceId, authorization!)
    );
  }
  const unregister = onProtectedWipe(relockedSpaceId => {
    if (relockedSpaceId === undefined || relockedSpaceId === spaceId)
      controller.abort();
  });
  const workId = `import:${crypto.randomUUID()}`;
  const report = createImportReport(true);
  showImportProgress(workId, "Checking files", 0, total);
  try {
    const review = await reviewImport({
      files,
      paths,
      signal,
      reportSkipped: false,
      onInspectionError: () => report.failed(),
      onProgress: (completed, total) =>
        showImportProgress(workId, "Checking files", completed, total),
    });
    report.skip(review.skipped);
    const sources = [...review.files, ...review.paths];
    showImportProgress(workId, "Adding files", 0, sources.length);
    for (const [index, source] of sources.entries()) {
      if (!active()) break;
      let upload: ProtectedUpload | undefined;
      try {
        let captureDate: number | undefined;
        if (typeof source === "string") {
          upload = await sessionUploadPath(
            spaceId,
            epoch,
            source,
            review.choice,
          );
          captureDate = upload.captureDate;
        } else {
          captureDate = (await earliestCaptureDate([source])) ?? undefined;
          if (!active()) break;
          const [file] = await applyReviewTo(review, [source]);
          if (!active()) break;
          upload = await uploadProtectedFile(spaceId, epoch, file, undefined, {
            signal,
            batch: true,
          });
        }
        if (!active()) break;
        await sessionCreateMemory(spaceId, epoch, {
          kind: "file",
          files: [upload],
          captureDate,
        });
        upload = undefined;
        report.added();
      } catch {
        if (!active()) break;
        report.failed();
      } finally {
        if (upload) await cancelProtectedUploads(spaceId, epoch, [upload]);
      }
      showImportProgress(workId, "Adding files", index + 1, sources.length);
    }
    if (active() && report.addedCount > 0) await invalidate("vault:space");
  } catch (error) {
    if (active()) throw error;
  } finally {
    unregister();
    activity.finishWork(workId);
  }
  report.publish(active() ? undefined : total);
  return report.addedCount;
}
