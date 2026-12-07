import { Node, mergeAttributes } from "@tiptap/core";
import { mount, unmount } from "svelte";
import FileAttachmentNode from "./FileAttachmentNode.svelte";
import { holdToLift } from "./blocks/holdToLift";

export interface FileInspectRequest extends FileAttachmentAttributes {
  kind: "file";
}

interface FileAttachmentOptions {
  onInspect: (request: FileInspectRequest) => void;
}

export interface FileAttachmentAttributes {
  attachmentId: string;
  fileName: string;
  fileSize: number;
  mimeType: string;
}

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    fileAttachment: {
      /**
       * Insert a file attachment node
       */
      setFileAttachment: (attributes: FileAttachmentAttributes) => ReturnType;
    };
  }
}

export const FileAttachmentExtension = Node.create<FileAttachmentOptions>({
  name: "fileAttachment",
  group: "block",
  atom: true,

  addOptions() {
    return { onInspect: () => {} };
  },

  addAttributes() {
    return {
      attachmentId: {
        default: null,
        parseHTML: element => element.getAttribute("data-attachment-id"),
        renderHTML: attributes => ({
          "data-attachment-id": attributes.attachmentId,
        }),
      },
      fileName: {
        default: null,
        parseHTML: element => element.getAttribute("data-file-name"),
        renderHTML: attributes => ({
          "data-file-name": attributes.fileName,
        }),
      },
      fileSize: {
        default: 0,
        parseHTML: element =>
          parseInt(element.getAttribute("data-file-size") || "0", 10),
        renderHTML: attributes => ({
          "data-file-size": String(attributes.fileSize),
        }),
      },
      mimeType: {
        default: "application/octet-stream",
        parseHTML: element => element.getAttribute("data-mime-type"),
        renderHTML: attributes => ({
          "data-mime-type": attributes.mimeType,
        }),
      },
    };
  },

  parseHTML() {
    return [
      {
        tag: 'div[data-type="file-attachment"]',
      },
    ];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "div",
      mergeAttributes(HTMLAttributes, { "data-type": "file-attachment" }),
    ];
  },

  addCommands() {
    return {
      setFileAttachment:
        (attributes: FileAttachmentAttributes) =>
        ({ commands }) => {
          return commands.insertContent({
            type: this.name,
            attrs: attributes,
          });
        },
    };
  },

  addNodeView() {
    return ({ node, HTMLAttributes, getPos, view }) => {
      const dom = document.createElement("div");
      dom.classList.add("file-attachment-wrapper");
      Object.entries(HTMLAttributes).forEach(([key, value]) => {
        if (value !== null && value !== undefined) {
          dom.setAttribute(key, String(value));
        }
      });

      let currentAttrs = $state(attributesOf(node.attrs));
      const hold = holdToLift(dom, view, () => getPos());
      const onInspect = this.options.onInspect;

      const component = mount(FileAttachmentNode, {
        target: dom,
        props: {
          get attachmentId() {
            return currentAttrs.attachmentId;
          },
          get fileName() {
            return currentAttrs.fileName;
          },
          get fileSize() {
            return currentAttrs.fileSize;
          },
          get mimeType() {
            return currentAttrs.mimeType;
          },
          onOpen() {
            if (hold.consumedTap()) return;
            onInspect({ kind: "file", ...currentAttrs });
          },
        },
      });

      return {
        dom,
        destroy() {
          hold.destroy();
          unmount(component);
        },
        stopEvent(event) {
          return event.type === "click" || event.type === "mousedown";
        },
        ignoreMutation: () => true,
        update(updatedNode) {
          if (updatedNode.type.name !== "fileAttachment") {
            return false;
          }
          currentAttrs = attributesOf(updatedNode.attrs);
          return true;
        },
      };
    };
  },
});

function attributesOf(
  attrs: Record<string, unknown>,
): FileAttachmentAttributes {
  return {
    attachmentId: attrs.attachmentId as string,
    fileName: attrs.fileName as string,
    fileSize: attrs.fileSize as number,
    mimeType: attrs.mimeType as string,
  };
}
