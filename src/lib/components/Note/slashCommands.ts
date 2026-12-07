import { Extension, type Editor, type Range } from "@tiptap/core";
import { PluginKey, type SelectionBookmark } from "@tiptap/pm/state";
import Suggestion, { exitSuggestion } from "@tiptap/suggestion";

import type { SlashCommandItem } from "$types";
import {
  blockChoices,
  type BlockChoice,
  type UploadSource,
} from "./dock/commands";
import { editorMenuCopy } from "./menus/copy";
import { createMenuRenderer } from "./menus/suggestionRenderer";
import { filterByTitle } from "./menus/titleFilter";
import { createTriggerOptions, MENU_PRIORITY } from "./menus/triggerGuards";

export interface BlockInsertion {
  selection: SelectionBookmark;
  doc: Editor["state"]["doc"];
}

type SlashCommandHandler = (props: {
  editor: Editor;
  range: Range;
  insertBelow?: BlockInsertion;
}) => void;

export type UploadHandlers = Partial<Record<UploadSource, SlashCommandHandler>>;

interface CreateSlashCommandsExtensionOptions {
  onInlineImage?: SlashCommandHandler;
  onFile?: SlashCommandHandler;
}

const slashMenuKey = new PluginKey("slashMenuSuggestion");

function slashItem(
  choice: BlockChoice,
  uploads: UploadHandlers,
): SlashCommandItem {
  return {
    title: choice.title,
    icon: choice.icon,
    command: ({ editor, range }) => {
      const { how } = choice;
      if (how.kind === "upload") {
        exitSuggestion(editor.view, slashMenuKey);
        uploads[how.source]?.({ editor, range });
        return;
      }
      how.apply(editor.chain().focus().deleteRange(range)).run();
    },
  };
}

export function uploadHandlers(editor: Editor): UploadHandlers {
  const storage = editor.storage as unknown as {
    slashCommands?: { uploads: UploadHandlers };
  };
  return storage.slashCommands?.uploads ?? {};
}

export function createSlashCommandsExtension(
  options: CreateSlashCommandsExtensionOptions = {},
) {
  const uploads: UploadHandlers = {
    image: options.onInlineImage,
    file: options.onFile,
  };
  const commands = blockChoices({
    image: !!uploads.image,
    file: !!uploads.file,
  }).map(choice => slashItem(choice, uploads));

  return Extension.create({
    name: "slashCommands",
    priority: MENU_PRIORITY,

    addStorage() {
      return { uploads };
    },

    addProseMirrorPlugins() {
      return [
        Suggestion<SlashCommandItem, SlashCommandItem>({
          editor: this.editor,
          pluginKey: slashMenuKey,
          ...createTriggerOptions<SlashCommandItem>(slashMenuKey, "/"),
          items: ({ query }) => filterByTitle(commands, query),
          command: ({ editor, range, props }) => {
            props.command({ editor, range });
          },
          render: createMenuRenderer<SlashCommandItem>(slashMenuKey, {
            closeLabel: editorMenuCopy.block.closeLabel,
            closeWhenEmpty: true,
            entries: items =>
              items.map(item => ({
                id: item.title,
                title: item.title,
                icon: item.icon,
              })),
            hint: () => null,
          }),
        }),
      ];
    },
  });
}
