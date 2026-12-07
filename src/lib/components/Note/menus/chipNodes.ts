import { mergeAttributes, Node } from "@tiptap/core";
import { DATE_CHIP_NAME, TAG_CHIP_NAME } from "./chipNames";
import { formatChipDate, formatChipDisplayDate } from "./dates";

export const DateChip = Node.create({
  name: DATE_CHIP_NAME,
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      date: {
        default: null,
        parseHTML: element => element.getAttribute("data-date"),
        renderHTML: attributes => ({ "data-date": attributes.date }),
      },
      label: {
        default: null,
        parseHTML: element => element.getAttribute("data-label"),
        renderHTML: attributes =>
          attributes.label ? { "data-label": attributes.label } : {},
      },
    };
  },

  parseHTML() {
    return [{ tag: 'span[data-type="date-chip"]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    return [
      "span",
      mergeAttributes(HTMLAttributes, {
        "data-type": "date-chip",
        class: "note-chip date-chip",
      }),
      formatChipDisplayDate(node.attrs.date),
    ];
  },

  renderText({ node }) {
    return formatChipDate(node.attrs.date);
  },
});

export const TagChip = Node.create({
  name: TAG_CHIP_NAME,
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      name: {
        default: "",
        parseHTML: element => element.getAttribute("data-tag"),
        renderHTML: attributes => ({ "data-tag": attributes.name }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'span[data-type="tag-chip"]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    return [
      "span",
      mergeAttributes(HTMLAttributes, {
        "data-type": "tag-chip",
        class: "note-chip tag-chip",
      }),
      `#${node.attrs.name}`,
    ];
  },

  renderText({ node }) {
    return `#${node.attrs.name}`;
  },
});
