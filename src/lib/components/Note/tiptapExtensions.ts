import {
  mergeAttributes,
  Node,
  type AnyExtension,
  type Attributes,
  type NodeViewRenderer,
} from "@tiptap/core";
import CodeBlock from "@tiptap/extension-code-block";
import Bold from "@tiptap/extension-bold";
import Blockquote from "@tiptap/extension-blockquote";
import Code from "@tiptap/extension-code";
import Document from "@tiptap/extension-document";
import Heading from "@tiptap/extension-heading";
import HorizontalRule from "@tiptap/extension-horizontal-rule";
import Image from "@tiptap/extension-image";
import Italic from "@tiptap/extension-italic";
import Link from "@tiptap/extension-link";
import { ListKit, TaskItem } from "@tiptap/extension-list";
import Paragraph from "@tiptap/extension-paragraph";
import Strike from "@tiptap/extension-strike";
import { TableKit } from "@tiptap/extension-table";
import { NoteTable } from "./extensions/table/tableNode";
import { TableControls } from "./extensions/table/tableControls";
import Text from "@tiptap/extension-text";
import Typography from "@tiptap/extension-typography";
import Underline from "@tiptap/extension-underline";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { Transaction } from "@tiptap/pm/state";
import { DateChip, TagChip } from "./menus/chipNodes";
import { createTextStyleExtensions } from "./extensions/textStyle";
import { columnsExtensions } from "./extensions/columns";
import {
  TableTouchResize,
  TABLE_COLUMN_FLOOR_PX,
  TABLE_PREVIEW_MIN_PX,
} from "./extensions/table/touchResize";
import { veilExtensions } from "./extensions/veil";
import { noteImageSrc } from "../../utils/attachmentUrl";
import { noteImageAttachmentId } from "../../utils/imageDerivative";
import {
  noteImageView,
  type ImageInspectRequest,
} from "./blocks/noteImageView";

const NoteImage = Image.extend({
  addAttributes() {
    const attributes = this.parent?.() as Attributes | undefined;
    return {
      ...attributes,
      src: {
        ...attributes?.src,
        renderHTML: attributes => ({
          src:
            typeof attributes.src === "string"
              ? noteImageSrc(attributes.src)
              : attributes.src,
        }),
      },
    };
  },
});

export const PREVIEW_IMAGE_SOURCE = "data-nk-src";

// Previews leave a stored image without `src`: `sizePreviewImages` picks the copy for the
// width the card draws it at, so a card never fetches or decodes the original.
const NotePreviewImage = Image.extend({
  addAttributes() {
    const attributes = this.parent?.() as Attributes | undefined;
    return {
      ...attributes,
      src: {
        ...attributes?.src,
        renderHTML: attributes => {
          const src =
            typeof attributes.src === "string" ? attributes.src : null;
          if (src && noteImageAttachmentId(src)) {
            return {
              [PREVIEW_IMAGE_SOURCE]: src,
              loading: "lazy",
              decoding: "async",
            };
          }
          return {
            src: src ? noteImageSrc(src) : attributes.src,
            loading: "lazy",
            decoding: "async",
          };
        },
      },
    };
  },
});

export type TaskItemState = "pending" | "completed" | "canceled";

function generateTaskId(): string {
  return crypto.randomUUID().replace(/-/g, "");
}

function stateFromChecked(checked: boolean): TaskItemState {
  return checked ? "completed" : "pending";
}

function checkedFromState(state: TaskItemState | null | undefined): boolean {
  return state === "completed";
}

const AppTaskItem = TaskItem.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      id: {
        default: null,
        keepOnSplit: false,
        parseHTML: element => element.getAttribute("data-task-id"),
        renderHTML: attributes =>
          attributes.id ? { "data-task-id": attributes.id } : {},
      },
      state: {
        default: "pending",
        keepOnSplit: false,
        parseHTML: element => {
          const state = element.getAttribute("data-task-state");
          if (
            state === "pending" ||
            state === "completed" ||
            state === "canceled"
          ) {
            return state;
          }
          const checked = element.getAttribute("data-checked");
          return checked === "" || checked === "true" ? "completed" : "pending";
        },
        renderHTML: attributes => ({
          "data-task-state": attributes.state,
        }),
      },
      comment: {
        default: null,
        parseHTML: element => element.getAttribute("data-task-comment"),
        renderHTML: attributes =>
          attributes.comment ? { "data-task-comment": attributes.comment } : {},
      },
      completedCount: {
        default: 0,
        keepOnSplit: false,
        parseHTML: element =>
          parseInt(
            element.getAttribute("data-task-completed-count") || "0",
            10,
          ) || 0,
        renderHTML: attributes =>
          attributes.completedCount
            ? { "data-task-completed-count": String(attributes.completedCount) }
            : {},
      },
    };
  },

  addProseMirrorPlugins() {
    const parentPlugins = this.parent?.() ?? [];
    const pluginKey = new PluginKey("appTaskItemSync");

    return [
      ...parentPlugins,
      new Plugin({
        key: pluginKey,
        appendTransaction: (_transactions, _oldState, newState) => {
          let tr: Transaction | null = null;
          let changed = false;
          const seenIds = new Set<string>();

          newState.doc.descendants((node, pos) => {
            if (node.type.name !== "taskItem") return;

            const attrs = { ...node.attrs };
            let nodeChanged = false;

            // Copy/paste duplicates ids; regenerate so schedule targeting
            // stays unambiguous.
            if (!attrs.id || seenIds.has(attrs.id)) {
              attrs.id = generateTaskId();
              nodeChanged = true;
            }
            seenIds.add(attrs.id);

            const state = (attrs.state as TaskItemState | null) ?? "pending";
            const checked = attrs.checked === true;

            if (checked !== checkedFromState(state)) {
              attrs.state = stateFromChecked(checked);
              nodeChanged = true;
            } else if (attrs.checked !== checkedFromState(state)) {
              attrs.checked = checkedFromState(state);
              nodeChanged = true;
            }

            if (nodeChanged) {
              tr = (tr ?? newState.tr).setNodeMarkup(pos, undefined, attrs);
              changed = true;
            }
          });

          return changed ? tr : null;
        },
      }),
    ];
  },
});

interface SharedNoteExtensionsOptions {
  codeBlock?: AnyExtension;
  image?: AnyExtension;
  extraExtensions?: AnyExtension[];
  /** Interactive node view for task items (editor only; previews stay stock). */
  taskItemNodeView?: NodeViewRenderer;
  card?: boolean;
  preview?: boolean;
}

export function createSharedNoteExtensions({
  codeBlock = CodeBlock,
  image = NoteImage,
  extraExtensions = [],
  taskItemNodeView,
  card = false,
  preview = false,
}: SharedNoteExtensionsOptions = {}) {
  const taskItem = taskItemNodeView
    ? AppTaskItem.extend({
        addNodeView() {
          return taskItemNodeView;
        },
      })
    : AppTaskItem;

  return [
    Document,
    Paragraph,
    Text,
    Bold,
    Blockquote,
    Code,
    codeBlock,
    Heading.configure({
      levels: [1, 2, 3],
    }),
    HorizontalRule,
    ...columnsExtensions,
    image,
    Italic,
    Link.configure({
      defaultProtocol: "https",
      openOnClick: false,
    }),
    ListKit.configure({
      taskItem: false,
    }),
    taskItem.configure({
      nested: true,
    }),
    Strike,
    TableKit.configure({ table: false }),
    NoteTable.configure({
      resizable: true,
      cellMinWidth: card ? TABLE_PREVIEW_MIN_PX : TABLE_COLUMN_FLOOR_PX,
      handleWidth: tableHandleWidth(),
      renderWrapper: true,
    }),
    TableTouchResize,
    ...(card ? [] : [TableControls]),
    ...createTextStyleExtensions({ card }),
    Typography,
    Underline,
    ...veilExtensions(preview),
    ...extraExtensions,
  ];
}

function tableHandleWidth() {
  const touch =
    typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  return touch ? 16 : 7;
}

export function createEditorImageExtension(
  onInspect: (request: ImageInspectRequest) => void = () => {},
) {
  return NoteImage.extend({
    draggable: false,
    addNodeView() {
      return noteImageView(onInspect);
    },
  }).configure({
    inline: false,
    allowBase64: false,
    HTMLAttributes: {
      class: "editor-image",
      loading: "lazy",
    },
  });
}

export const StaticFileAttachmentExtension = Node.create({
  name: "fileAttachment",
  group: "block",
  atom: true,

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
        default: "Attached file",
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
    const fileName =
      typeof HTMLAttributes["data-file-name"] === "string" &&
      HTMLAttributes["data-file-name"].trim()
        ? HTMLAttributes["data-file-name"]
        : "Attached file";

    return [
      "div",
      mergeAttributes(HTMLAttributes, {
        "data-type": "file-attachment",
        class: "file-attachment-static",
      }),
      ["span", { class: "file-attachment-static__name" }, fileName],
    ];
  },
});

export function createNotePreviewExtensions() {
  return createSharedNoteExtensions({
    image: NotePreviewImage,
    card: true,
    extraExtensions: [StaticFileAttachmentExtension, DateChip, TagChip],
    preview: true,
  });
}
