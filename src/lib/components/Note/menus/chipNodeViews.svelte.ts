import type { Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import { mount, unmount } from "svelte";
import DateChipNode from "../DateChipNode.svelte";
import TagChipNode from "../TagChipNode.svelte";
import { DATE_CHIP_NAME } from "./chipNames";
import { DateChip, TagChip } from "./chipNodes";
import { formatChipDate, parseIsoDate } from "./dates";
import type { DatePickRequest } from "./types";

export interface DateChipViewOptions {
  onEditDate: (request: DatePickRequest) => void;
}

export interface TagChipViewOptions {
  getTagColor: (name: string) => Promise<string | null>;
}

function changeChipDate(editor: Editor, pos: number, isoDate: string) {
  editor
    .chain()
    .focus()
    .command(({ tr }) => {
      const chip = tr.doc.nodeAt(pos);
      if (chip?.type.name !== DATE_CHIP_NAME) return false;
      tr.setNodeMarkup(pos, undefined, {
        ...chip.attrs,
        date: isoDate,
        label: formatChipDate(isoDate),
      });
      tr.setSelection(TextSelection.create(tr.doc, pos + chip.nodeSize));
      return true;
    })
    .run();
}

export const DateChipView = DateChip.extend<DateChipViewOptions>({
  addOptions() {
    return { onEditDate: () => {} };
  },

  addNodeView() {
    const { onEditDate } = this.options;

    return ({ node, editor, getPos }) => {
      const dom = document.createElement("span");
      dom.className = "note-chip-host";
      const current = $state({ date: node.attrs.date as string });

      const component = mount(DateChipNode, {
        target: dom,
        props: {
          get date() {
            return current.date;
          },
          onActivate: (anchor: HTMLElement) => {
            onEditDate({
              anchorRect: anchor.getBoundingClientRect(),
              selected: parseIsoDate(current.date) ? current.date : null,
              onSelect: isoDate => {
                const pos = getPos();
                if (pos !== undefined) changeChipDate(editor, pos, isoDate);
              },
              onCancel: () => editor.commands.focus(),
            });
          },
        },
      });

      return {
        dom,
        update(updated) {
          if (updated.type !== node.type) return false;
          current.date = updated.attrs.date;
          return true;
        },
        destroy() {
          unmount(component);
        },
      };
    };
  },
});

export const TagChipView = TagChip.extend<TagChipViewOptions>({
  addOptions() {
    return { getTagColor: async () => null };
  },

  addNodeView() {
    const { getTagColor } = this.options;

    return ({ node }) => {
      const dom = document.createElement("span");
      dom.className = "note-chip-host";
      const current = $state<{ name: string; color: string | null }>({
        name: node.attrs.name as string,
        color: null,
      });

      const loadColor = (name: string) => {
        void getTagColor(name)
          .then(color => {
            if (current.name === name) current.color = color;
          })
          .catch(() => {});
      };
      loadColor(current.name);

      const component = mount(TagChipNode, {
        target: dom,
        props: {
          get name() {
            return current.name;
          },
          get color() {
            return current.color;
          },
        },
      });

      return {
        dom,
        update(updated) {
          if (updated.type !== node.type) return false;
          if (updated.attrs.name !== current.name) {
            current.name = updated.attrs.name;
            current.color = null;
            loadColor(current.name);
          }
          return true;
        },
        destroy() {
          unmount(component);
        },
      };
    };
  },
});
