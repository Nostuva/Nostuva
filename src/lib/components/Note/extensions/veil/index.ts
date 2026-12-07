import type { AnyExtension } from "@tiptap/core";
import { Veil } from "./Veil";
import { VeilDecoyNode, VeilPreviewMark } from "./preview";

export { VEIL_MASK, HIDDEN_LABEL } from "./constants";
export { trackDecoysIn } from "./signal";
export { concealVeilsForPreview, maskVeilsInJson } from "./preview";

export function veilExtensions(preview: boolean): AnyExtension[] {
  return preview ? [VeilPreviewMark, VeilDecoyNode] : [Veil];
}
