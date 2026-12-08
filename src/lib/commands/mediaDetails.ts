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
  /** A safety copy still keeps the original: when it was taken, when it expires. */
  held_by_copy?: { from: number; until: number } | null;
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
  alsoFromSafetyCopies = false,
): Promise<boolean> {
  return invoke("remove_attachment_metadata", {
    memoryId,
    attachmentId,
    alsoFromSafetyCopies,
  });
}

export function shareAttachment(attachmentId: string): Promise<void> {
  return invoke("attachments_share", { attachmentId });
}

export function revealAttachment(attachmentId: string): Promise<void> {
  return invoke("attachments_reveal", { attachmentId });
}
