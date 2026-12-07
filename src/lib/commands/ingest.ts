import { invoke } from "@tauri-apps/api/core";
import { pickedDocument } from "$lib/utils/androidDocuments";
import { readImportBytes } from "$lib/utils/importBytes";
import { invalidate } from "$app/navigation";
import { activity, notice } from "$lib/runes/activity.svelte";
import { validateFiles, parseInvokeError } from "$lib/utils/errors";
import { pathBasename } from "$lib/utils/clipboard";
import { createImportReport, showImportProgress } from "./importReport";
import { cardThumbnails } from "$lib/utils/cardThumbnails";
import { reviewImport } from "$lib/privacy/reviewImport";
import type { FileUploadError, IngestResult } from "$lib/types";
import type { LocationChoice } from "./privacy";

export async function ingestFile(
  file: File,
  createMemory: boolean,
  locationChoice?: LocationChoice,
  spaceId?: string,
): Promise<IngestResult> {
  const document = pickedDocument(file);
  if (document) {
    return invoke<IngestResult>("ingest_document", {
      uri: document.uri,
      name: file.name,
      mimeType: file.type || document.mimeType || "application/octet-stream",
      createMemory,
      locationChoice,
      ...(spaceId ? { spaceId } : {}),
    });
  }
  const uint8 = await readImportBytes(file);
  const CHUNK = 65536;
  let binary = "";
  for (let i = 0; i < uint8.length; i += CHUNK) {
    binary += String.fromCharCode(
      ...uint8.subarray(i, Math.min(i + CHUNK, uint8.length)),
    );
  }
  const bytesBase64 = btoa(binary);
  const mimeType = file.type || "application/octet-stream";

  return invoke<IngestResult>("ingest_file", {
    input: {
      bytes_base64: bytesBase64,
      original_name: file.name,
      mime_type: mimeType,
      create_memory: createMemory,
      location_choice: locationChoice,
      ...(spaceId ? { space_id: spaceId } : {}),
    },
  });
}

export async function ingestPath(
  path: string,
  createMemory: boolean,
  locationChoice?: LocationChoice,
  spaceId?: string,
): Promise<IngestResult> {
  return invoke<IngestResult>("ingest_path", {
    path,
    createMemory,
    locationChoice,
    ...(spaceId ? { spaceId } : {}),
  });
}

export async function ingestReviewedFile(
  file: File,
  createMemory: boolean,
): Promise<IngestResult | null> {
  const review = await reviewImport({ files: [file] });
  if (review.files.length === 0) return null;
  return ingestFile(file, createMemory, review.choice);
}

export async function linkMemoryAttachment(
  memoryId: string,
  attachmentId: string,
  position?: number,
): Promise<void> {
  return invoke("link_memory_attachment", {
    memoryId,
    attachmentId,
    position,
  });
}

/**
 * Overwrite the bytes of an existing attachment in place (same id), e.g. after
 * baking annotations into a PDF. The attachment URL stays valid.
 */
export async function replaceAttachmentBytes(
  attachmentId: string,
  bytes: Uint8Array,
  mimeType: string,
): Promise<void> {
  const CHUNK = 65536;
  let binary = "";
  for (let i = 0; i < bytes.length; i += CHUNK) {
    binary += String.fromCharCode(
      ...bytes.subarray(i, Math.min(i + CHUNK, bytes.length)),
    );
  }
  const bytesBase64 = btoa(binary);

  await invoke("replace_attachment_bytes", {
    attachmentId,
    bytesBase64,
    mimeType,
  });
  cardThumbnails.forget(attachmentId);
}

export interface IngestFilesOptions {
  files: File[];
  createMemory: boolean;
  spaceId?: string;
  onSuccess?: (file: File, result: IngestResult) => void | Promise<void>;
  onError?: (file: File, error: FileUploadError) => void | Promise<void>;
  invalidateMemories?: boolean;
  showNotices?: boolean;
}

export interface IngestFilesResult {
  successCount: number;
  failCount: number;
  invalidCount: number;
  results: IngestResult[];
}

export async function ingestFiles(
  options: IngestFilesOptions,
): Promise<IngestFilesResult> {
  const id = `import:${crypto.randomUUID()}`;
  try {
    return await runIngestFiles(options, id);
  } finally {
    activity.finishWork(id);
  }
}

async function runIngestFiles(
  options: IngestFilesOptions,
  workId: string,
): Promise<IngestFilesResult> {
  const {
    files,
    createMemory,
    spaceId,
    onSuccess,
    onError,
    invalidateMemories = true,
    showNotices = true,
  } = options;

  const { valid: validFiles, errors } = validateFiles(files);
  showImportProgress(workId, "Checking files", 0, validFiles.length);

  const report = createImportReport();
  for (const { file, error } of errors)
    report.failed(file.name, error.details ?? error.message);

  const { files: valid, choice } = await reviewImport({
    files: validFiles,
    onProgress: (completed, total) =>
      showImportProgress(workId, "Checking files", completed, total),
  });
  showImportProgress(workId, "Adding files", 0, valid.length);

  let successCount = 0;
  let failCount = 0;
  const results: IngestResult[] = [];

  for (const file of valid) {
    try {
      const result = await ingestFile(file, createMemory, choice, spaceId);
      successCount++;
      report.added(file.name);
      results.push(result);
      await onSuccess?.(file, result);
    } catch (error) {
      failCount++;
      const appError = parseInvokeError(error);
      report.failed(
        file.name,
        error instanceof Error
          ? error.message
          : (appError.details ?? appError.message),
      );
      await onError?.(file, appError);
    }
    showImportProgress(
      workId,
      "Adding files",
      successCount + failCount,
      valid.length,
    );
  }

  if (successCount > 0 && invalidateMemories) {
    await invalidate("memories:list");
  }

  if (showNotices) report.publish();

  return {
    successCount,
    failCount,
    invalidCount: errors.length,
    results,
  };
}

export interface IngestPathsOptions {
  paths: string[];
  createMemory: boolean;
  spaceId?: string;
}

export async function ingestPaths(
  options: IngestPathsOptions,
): Promise<number> {
  const id = `import:${crypto.randomUUID()}`;
  try {
    return await runIngestPaths(options, id);
  } finally {
    activity.finishWork(id);
  }
}

async function runIngestPaths(
  options: IngestPathsOptions,
  workId: string,
): Promise<number> {
  const { createMemory, spaceId } = options;
  const report = createImportReport();
  showImportProgress(workId, "Checking files", 0, options.paths.length);
  const { paths, choice } = await reviewImport({
    paths: options.paths,
    onProgress: (completed, total) =>
      showImportProgress(workId, "Checking files", completed, total),
    onInspectionError: source =>
      report.failed(pathBasename(String(source)), "Couldn't check this file"),
  });
  showImportProgress(workId, "Adding files", 0, paths.length);

  for (const [index, path] of paths.entries()) {
    try {
      await ingestPath(path, createMemory, choice, spaceId);
      report.added(pathBasename(path));
    } catch (error) {
      const failure = parseInvokeError(error);
      report.failed(pathBasename(path), failure.details ?? failure.message);
    }
    showImportProgress(workId, "Adding files", index + 1, paths.length);
  }

  if (report.addedCount > 0) await invalidate("memories:list");
  report.publish();

  const successCount = report.addedCount;
  return successCount;
}
