import { Extension, type Editor, type Range } from "@tiptap/core";
import { PluginKey } from "@tiptap/pm/state";
import Suggestion from "@tiptap/suggestion";
import { normalizeTagName } from "../../../utils/tagName";
import { editorMenuCopy } from "./copy";
import { TAG_CHIP_NAME } from "./chipNames";
import { createMenuRenderer } from "./suggestionRenderer";
import {
  buildTagRows,
  tagMenuHint,
  tagRowEntry,
  tagsMatchingPrefix,
  type TagRow,
} from "./tags";
import { collectTagNames } from "./tagSync";
import { createTriggerOptions, MENU_PRIORITY } from "./triggerGuards";

export interface TagMenuOptions {
  searchTags: (prefix: string) => Promise<string[]>;
}

const tagMenuKey = new PluginKey("tagMenuSuggestion");

export function tagChipContent(name: string) {
  return [
    { type: TAG_CHIP_NAME, attrs: { name } },
    { type: "text", text: " " },
  ];
}

function insertTagChip(editor: Editor, range: Range, name: string) {
  editor.chain().focus().insertContentAt(range, tagChipContent(name)).run();
}

export const TagMenu = Extension.create<TagMenuOptions>({
  name: "tagMenu",
  priority: MENU_PRIORITY,

  addOptions() {
    return { searchTags: async () => [] };
  },

  addProseMirrorPlugins() {
    const { searchTags } = this.options;

    return [
      Suggestion<TagRow, TagRow>({
        editor: this.editor,
        pluginKey: tagMenuKey,
        ...createTriggerOptions<TagRow>(tagMenuKey, "#"),
        items: async ({ query, editor }) => {
          const stored = await searchTags(normalizeTagName(query)).catch(
            () => [],
          );
          const inNote = tagsMatchingPrefix(
            collectTagNames(editor.state.doc),
            query,
          );
          return buildTagRows(query, [...stored, ...inNote]);
        },
        command: ({ editor, range, props: row }) => {
          insertTagChip(editor, range, row.name);
        },
        render: createMenuRenderer<TagRow>(tagMenuKey, {
          closeLabel: editorMenuCopy.tag.closeLabel,
          closeWhenEmpty: false,
          entries: rows => rows.map(tagRowEntry),
          hint: (rows, query) => tagMenuHint(rows, query),
        }),
      }),
    ];
  },
});
