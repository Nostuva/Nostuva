import { invoke } from "@tauri-apps/api/core";

export interface MediaMetadata {
  camera: string | null;
  lens: string | null;
  exposure: string | null;
  place: string | null;
  profile: string | null;
  video: string | null;
  sound: string | null;
  embedded: boolean;
  removal_reason: string | null;
}

export function attachmentMediaDetails(
  attachmentId: string,
): Promise<MediaMetadata> {
  return invoke("attachment_media_details", { attachmentId });
}

export function sessionMediaDetails(
  spaceId: string,
  mediaId: string,
  epoch: number,
): Promise<MediaMetadata> {
  return invoke("session_media_details", { spaceId, mediaId, epoch });
}

export function removeAttachmentMetadata(
  memoryId: string,
  attachmentId: string,
): Promise<boolean> {
  return invoke("remove_attachment_metadata", { memoryId, attachmentId });
}

export function shareAttachment(attachmentId: string): Promise<void> {
  return invoke("attachments_share", { attachmentId });
}

export function revealAttachment(attachmentId: string): Promise<void> {
  return invoke("attachments_reveal", { attachmentId });
}
