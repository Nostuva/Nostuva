import { invoke } from "@tauri-apps/api/core";

export interface StoredThumbnail {
  width: number;
  height: number;
  byte_size: number;
}

export function saveAttachmentThumbnail(
  attachmentId: string,
  bytesBase64: string,
): Promise<StoredThumbnail> {
  return invoke("save_attachment_thumbnail", { attachmentId, bytesBase64 });
}
