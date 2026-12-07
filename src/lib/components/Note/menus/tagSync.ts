import { Extension } from "@tiptap/core";
import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { tagKey, uniqueTagsByKey } from "../../../utils/tagName";
import { TAG_CHIP_NAME } from "./chipNames";

export interface TagChange {
  added: string[];
  removed: string[];
}

export function collectTagNames(doc: ProseMirrorNode): Set<string> {
  const names: string[] = [];
  doc.descendants(node => {
    if (node.type.name === TAG_CHIP_NAME && node.attrs.name) {
      names.push(node.attrs.name as string);
    }
  });
  return new Set(uniqueTagsByKey(names));
}

export function diffTagNames(
  before: ProseMirrorNode,
  after: ProseMirrorNode,
): TagChange {
  const previous = collectTagNames(before);
  const current = collectTagNames(after);
  const previousKeys = new Set([...previous].map(tagKey));
  const currentKeys = new Set([...current].map(tagKey));
  return {
    added: [...current].filter(name => !previousKeys.has(tagKey(name))),
    removed: [...previous].filter(name => !currentKeys.has(tagKey(name))),
  };
}

export function createTagSyncPlugin(
  onChange: (change: TagChange) => void,
): Plugin {
  return new Plugin({
    key: new PluginKey("tagChipSync"),
    view: () => ({
      update: (view, previousState) => {
        if (previousState.doc.eq(view.state.doc)) return;
        const change = diffTagNames(previousState.doc, view.state.doc);
        if (change.added.length > 0 || change.removed.length > 0) {
          onChange(change);
        }
      },
    }),
  });
}

export interface TagSyncOptions {
  onChange: (change: TagChange) => void;
}

export const TagChipSync = Extension.create<TagSyncOptions>({
  name: "tagChipSync",

  addOptions() {
    return { onChange: () => {} };
  },

  addProseMirrorPlugins() {
    return [createTagSyncPlugin(change => this.options.onChange(change))];
  },
});
