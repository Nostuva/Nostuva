import { invoke } from "@tauri-apps/api/core";

export function openAttachmentInSystemPlayer(
  attachmentId: string,
): Promise<void> {
  return invoke("attachments_open", { attachmentId });
}
