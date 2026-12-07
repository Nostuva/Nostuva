import type { NodeViewRenderer } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection } from "@tiptap/pm/state";
import { noteImageSrc } from "../../../utils/attachmentUrl";
import {
  noteImageAttachmentId,
  noteImageDisplaySrc,
} from "../../../utils/imageDerivative";
import { watchWidth } from "../../../runes/elementWidth.svelte";
import { holdToLift } from "./holdToLift";

export const MIN_IMAGE_WIDTH = 64;

export interface ImageInspectRequest {
  kind: "image";
  src: string;
  alt: string;
}

export function clampImageWidth(width: number, available: number) {
  return Math.round(Math.max(MIN_IMAGE_WIDTH, Math.min(width, available)));
}

function widthStyle(width: unknown) {
  const pixels = Number(width);
  return Number.isFinite(pixels) && pixels > 0 ? `${pixels}px` : "";
}

export function noteImageView(
  onInspect: (request: ImageInspectRequest) => void,
): NodeViewRenderer {
  return ({ node: initial, getPos, view }) => {
    let node: PMNode = initial;
    const dom = document.createElement("div");
    dom.className = "note-image";
    const frame = document.createElement("div");
    frame.className = "note-image__frame";
    const img = document.createElement("img");
    img.className = "editor-image";
    img.draggable = false;
    img.decoding = "async";
    img.loading = "lazy";
    const handle = document.createElement("button");
    handle.type = "button";
    handle.className = "note-image__resize";
    handle.tabIndex = -1;
    handle.setAttribute("aria-label", "Resize image");
    handle.title = "Drag to resize, double-click for full size";
    frame.append(img, handle);
    dom.append(frame);

    // A stored image is shown from a copy sized to the width it is drawn at (known once the
    // block is laid out); the original is only for the inspector.
    let blockWidth = 0;
    function displaySrc(): string | null {
      const src = String(node.attrs.src ?? "");
      const id = noteImageAttachmentId(src);
      if (!id) return noteImageSrc(src);
      const sized = Number(node.attrs.width);
      const drawn =
        Number.isFinite(sized) && sized > 0
          ? Math.min(sized, blockWidth)
          : blockWidth;
      if (!blockWidth) return null;
      return noteImageDisplaySrc(id, drawn) ?? noteImageSrc(src);
    }

    function render() {
      const next = displaySrc();
      if (next === null) img.removeAttribute("src");
      else if (img.getAttribute("src") !== next) img.src = next;
      img.alt = String(node.attrs.alt ?? "");
      if (node.attrs.title) img.title = String(node.attrs.title);
      frame.style.width = widthStyle(node.attrs.width);
      dom.classList.toggle("is-sized", !!frame.style.width);
    }
    render();

    const hold = holdToLift(img, view, () => getPos());
    const stopWatching = watchWidth(dom, width => {
      if (width <= blockWidth) return;
      blockWidth = width;
      render();
    });

    function commitWidth(width: number | null) {
      const pos = getPos();
      if (pos === undefined || !view.editable) return;
      const tr = view.state.tr.setNodeMarkup(pos, undefined, {
        ...node.attrs,
        width,
        height: null,
      });
      tr.setSelection(NodeSelection.create(tr.doc, pos));
      view.dispatch(tr);
    }

    img.addEventListener("click", event => {
      if (hold.consumedTap() || event.defaultPrevented) return;
      event.preventDefault();
      onInspect({
        kind: "image",
        src: noteImageSrc(String(node.attrs.src ?? "")),
        alt: img.alt,
      });
    });

    handle.addEventListener("pointerdown", event => {
      if (
        !view.editable ||
        (event.pointerType === "mouse" && event.button !== 0)
      )
        return;
      event.preventDefault();
      event.stopPropagation();
      handle.setPointerCapture(event.pointerId);
      const startX = event.clientX;
      const startWidth = frame.getBoundingClientRect().width;
      const available = dom.getBoundingClientRect().width;
      dom.classList.add("is-resizing");
      let width = startWidth;
      function onMove(move: PointerEvent) {
        width = clampImageWidth(startWidth + move.clientX - startX, available);
        frame.style.width = `${width}px`;
      }
      function onEnd(end: PointerEvent) {
        handle.removeEventListener("pointermove", onMove);
        handle.removeEventListener("pointerup", onEnd);
        handle.removeEventListener("pointercancel", onEnd);
        dom.classList.remove("is-resizing");
        if (end.type === "pointercancel") {
          render();
          return;
        }
        if (Math.abs(width - startWidth) < 1) return;
        commitWidth(width);
      }
      handle.addEventListener("pointermove", onMove);
      handle.addEventListener("pointerup", onEnd);
      handle.addEventListener("pointercancel", onEnd);
    });

    handle.addEventListener("dblclick", event => {
      event.preventDefault();
      commitWidth(null);
    });

    return {
      dom,
      update(next) {
        if (next.type !== node.type) return false;
        node = next;
        render();
        return true;
      },
      selectNode() {
        dom.classList.add("is-selected");
      },
      deselectNode() {
        dom.classList.remove("is-selected");
      },
      stopEvent(event) {
        const target = event.target as Node | null;
        if (target && handle.contains(target)) return true;
        return event.type === "click" || event.type === "mousedown"
          ? target === img
          : false;
      },
      ignoreMutation: () => true,
      destroy() {
        stopWatching();
        hold.destroy();
      },
    };
  };
}
