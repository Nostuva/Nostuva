import { getSchema, type JSONContent } from "@tiptap/core";
import {
  DOMSerializer,
  Node as ProseMirrorNode,
  type Schema,
} from "@tiptap/pm/model";
import type { Attachment } from "svelte/attachments";
import {
  createNotePreviewExtensions,
  PREVIEW_IMAGE_SOURCE,
} from "./tiptapExtensions";
import { noteImageSrc } from "../../utils/attachmentUrl";
import {
  noteImageAttachmentId,
  noteImageDisplaySrc,
} from "../../utils/imageDerivative";
import { watchWidth } from "../../runes/elementWidth.svelte";

interface PreviewRenderer {
  schema: Schema;
  serializer: DOMSerializer;
  container: HTMLElement;
}

let renderer: PreviewRenderer | null = null;

function previewRenderer(): PreviewRenderer {
  if (renderer) return renderer;
  const schema = getSchema(createNotePreviewExtensions());
  renderer = {
    schema,
    serializer: DOMSerializer.fromSchema(schema),
    container: document.implementation
      .createHTMLDocument()
      .createElement("div"),
  };
  return renderer;
}

export function renderNotePreview(doc: JSONContent): string {
  const { schema, serializer, container } = previewRenderer();
  const fragment = ProseMirrorNode.fromJSON(schema, doc).content;
  container.replaceChildren(serializer.serializeFragment(fragment));
  const html = container.innerHTML;
  container.replaceChildren();
  return html;
}

/**
 * Gives each stored image of a rendered preview the copy for the preview's width (the
 * original on phones). Pass the preview HTML so a new render is sized again.
 */
export function sizePreviewImages(_html: string): Attachment<HTMLElement> {
  return container => {
    let peak = 0;
    return watchWidth(container, width => {
      if (width <= peak) return;
      peak = width;
      for (const img of container.querySelectorAll<HTMLImageElement>(
        `img[${PREVIEW_IMAGE_SOURCE}]`,
      )) {
        const src = img.getAttribute(PREVIEW_IMAGE_SOURCE) ?? "";
        const id = noteImageAttachmentId(src);
        const next = (id && noteImageDisplaySrc(id, peak)) || noteImageSrc(src);
        if (img.getAttribute("src") !== next) img.src = next;
      }
    });
  };
}
