import { invoke } from "@tauri-apps/api/core";

export interface SavedCopy {
  name: string | null;
  bytes: number;
}

const CHUNK = 65536;

const PROTECTED_NAME_REFUSAL =
  "Choose a new file name. A protected copy never replaces an existing file.";

export function protectedCopyFailure(failure: unknown): string | undefined {
  const message = failure instanceof Error ? failure.message : failure;
  return message === PROTECTED_NAME_REFUSAL
    ? PROTECTED_NAME_REFUSAL
    : undefined;
}

export function copyBytesBase64(bytes: Uint8Array) {
  let binary = "";
  for (let i = 0; i < bytes.length; i += CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  }
  return btoa(binary);
}

export function saveFileCopy(
  bytes: Uint8Array,
  fileName: string,
): Promise<SavedCopy | null> {
  return invoke<SavedCopy | null>(
    "save_file_copy",
    { bytesBase64: copyBytesBase64(bytes) },
    { headers: { "x-file-name": encodeURIComponent(fileName) } },
  );
}

export function saveAttachmentCopy(
  attachmentId: string,
  suggestedName?: string,
): Promise<SavedCopy | null> {
  return invoke<SavedCopy | null>("attachments_save_copy", {
    attachmentId,
    suggestedName,
  });
}
