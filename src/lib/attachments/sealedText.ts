import type { Attachment } from "svelte/attachments";

export function sealedText(sealed: boolean): Attachment<HTMLElement> {
  return node => {
    if (!sealed) return;
    node.setAttribute("autocorrect", "off");
  };
}
