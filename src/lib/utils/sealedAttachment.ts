import { sessionSpaces } from "$runes";
import type { Attachment } from "$lib/types";
import { attachmentUrl } from "./attachmentUrl";

type MaybeHeld = Pick<Attachment, "held_by"> | null | undefined;

export function isSealed(attachment: MaybeHeld): boolean {
  const vaults = attachment?.held_by;
  return !!vaults?.length && !vaults.some(vault => sessionSpaces.has(vault));
}

export function heldAttachmentUrl(
  attachment: Pick<Attachment, "id" | "held_by">,
): string {
  const url = attachmentUrl(attachment.id);
  if (!attachment.held_by?.length) return url;
  return `${url}?vault=${isSealed(attachment) ? "sealed" : "open"}`;
}
