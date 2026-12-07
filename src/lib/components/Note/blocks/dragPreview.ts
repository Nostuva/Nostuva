import type { Node as PMNode } from "@tiptap/pm/model";
import { noteImageSrc } from "../../../utils/attachmentUrl";
import {
  noteImageAttachmentId,
  noteImageDisplaySrc,
} from "../../../utils/imageDerivative";

const PREVIEW_IMAGE_WIDTH = 128;

const LABEL_CHARS = 64;

function clipped(text: string) {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length > LABEL_CHARS ? `${flat.slice(0, LABEL_CHARS)}…` : flat;
}

function tableSize(node: PMNode) {
  const rows = node.childCount;
  const cols = rows ? node.child(0).childCount : 0;
  return `${rows} × ${cols}`;
}

export function previewParts(node: PMNode): { kind: string; text: string } {
  const name = node.type.name;
  const text = clipped(node.textContent);
  switch (name) {
    case "heading":
      return { kind: `H${node.attrs.level}`, text: text || "Heading" };
    case "listItem":
      return { kind: "•", text: text || "List item" };
    case "taskItem":
      return { kind: "○", text: text || "To-do" };
    case "bulletList":
    case "orderedList":
    case "taskList":
      return { kind: "•", text: text || "List" };
    case "codeBlock":
      return { kind: "Code", text };
    case "table":
      return { kind: "Table", text: tableSize(node) };
    case "horizontalRule":
      return { kind: "Divider", text: "" };
    case "columns":
      return { kind: "Columns", text: `${node.childCount} side by side` };
    case "blockquote":
      return { kind: "Quote", text };
    case "fileAttachment":
      return { kind: "File", text: String(node.attrs.fileName ?? "") };
    default:
      return { kind: "", text: text || "Empty line" };
  }
}

export function createPreview(node: PMNode): HTMLElement {
  const preview = document.createElement("div");
  preview.className = "block-drag-preview";
  preview.setAttribute("aria-hidden", "true");
  if (node.type.name === "image" && typeof node.attrs.src === "string") {
    const thumb = document.createElement("img");
    const id = noteImageAttachmentId(node.attrs.src);
    thumb.src =
      (id && noteImageDisplaySrc(id, PREVIEW_IMAGE_WIDTH)) ||
      noteImageSrc(node.attrs.src);
    thumb.alt = "";
    thumb.draggable = false;
    preview.classList.add("block-drag-preview--image");
    preview.append(thumb);
    return preview;
  }
  const { kind, text } = previewParts(node);
  if (kind) {
    const tag = document.createElement("span");
    tag.className = "block-drag-preview__kind";
    tag.textContent = kind;
    preview.append(tag);
  }
  if (text) {
    const label = document.createElement("span");
    label.className = "block-drag-preview__text";
    if (node.type.name === "codeBlock") label.classList.add("is-code");
    label.textContent = text;
    preview.append(label);
  }
  return preview;
}
