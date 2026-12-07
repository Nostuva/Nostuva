import { Extension, type Editor, type Range } from "@tiptap/core";
import { PluginKey } from "@tiptap/pm/state";
import Suggestion, { exitSuggestion } from "@tiptap/suggestion";
import { editorMenuCopy } from "./copy";
import { DATE_CHIP_NAME } from "./chipNames";
import {
  readDateItems,
  dateMenuHint,
  formatChipDate,
  resolveRelativeDate,
  type DateMenuItem,
} from "./dates";
import { createMenuRenderer } from "./suggestionRenderer";
import { createTriggerOptions, MENU_PRIORITY } from "./triggerGuards";
import type { DatePickRequest } from "./types";

export interface DateMenuOptions {
  onPickDate: (request: DatePickRequest) => void;
  now: () => Date;
}

const dateMenuKey = new PluginKey("dateMenuSuggestion");

export function dateChipContent(isoDate: string) {
  return [
    {
      type: DATE_CHIP_NAME,
      attrs: { date: isoDate, label: formatChipDate(isoDate) },
    },
    { type: "text", text: " " },
  ];
}

function insertDateChip(editor: Editor, range: Range, isoDate: string) {
  const { doc } = editor.state;
  const end = Math.min(range.to, doc.content.size);
  const stillTrigger = doc.textBetween(range.from, end).startsWith("@");
  const target = stillTrigger
    ? { from: range.from, to: end }
    : { from: editor.state.selection.from, to: editor.state.selection.to };

  editor
    .chain()
    .focus()
    .insertContentAt(target, dateChipContent(isoDate))
    .run();
}

export const DateMenu = Extension.create<DateMenuOptions>({
  name: "dateMenu",
  priority: MENU_PRIORITY,

  addOptions() {
    return { onPickDate: () => {}, now: () => new Date() };
  },

  addProseMirrorPlugins() {
    const { onPickDate, now } = this.options;

    return [
      Suggestion<DateMenuItem, DateMenuItem>({
        editor: this.editor,
        pluginKey: dateMenuKey,
        ...createTriggerOptions<DateMenuItem>(dateMenuKey, "@"),
        items: ({ query }) => readDateItems(query, now()),
        command: ({ editor, range, props: item }) => {
          if (item.id !== "pick") {
            const date =
              item.date ??
              resolveRelativeDate(
                item.id as "today" | "tomorrow" | "yesterday",
                now(),
              );
            insertDateChip(editor, range, date);
            return;
          }

          const anchorRect = editor.view.coordsAtPos(range.from);
          exitSuggestion(editor.view, dateMenuKey);
          onPickDate({
            anchorRect: new DOMRect(
              anchorRect.left,
              anchorRect.top,
              0,
              anchorRect.bottom - anchorRect.top,
            ),
            selected: null,
            onSelect: isoDate => insertDateChip(editor, range, isoDate),
            onCancel: () => editor.commands.focus(),
          });
        },
        render: createMenuRenderer<DateMenuItem>(dateMenuKey, {
          closeLabel: editorMenuCopy.date.closeLabel,
          closeWhenEmpty: false,
          entries: items =>
            items.map(item => ({ id: item.id, title: item.title })),
          hint: (items, query) =>
            items.length ? null : dateMenuHint(query, now()),
        }),
      }),
    ];
  },
});
