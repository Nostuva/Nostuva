import type { Transaction } from "@tiptap/pm/state";
import type { PluginKey } from "@tiptap/pm/state";
import type { SuggestionOptions } from "@tiptap/suggestion";
import { isSuggestionAllowed } from "./context";
import { createFindSuggestionMatch, type TriggerChar } from "./triggerRules";

export const MENU_PRIORITY = 200;

const HISTORY_META = "history$";
const PASTE_LIKE_EVENTS = new Set(["paste", "drop", "cut"]);

export function isTypingTransaction(transaction: Transaction): boolean {
  if (!transaction.docChanged) return false;
  if (transaction.getMeta(HISTORY_META) !== undefined) return false;
  return !PASTE_LIKE_EVENTS.has(transaction.getMeta("uiEvent"));
}

export function createTriggerOptions<Item>(
  pluginKey: PluginKey,
  trigger: TriggerChar,
): Pick<
  SuggestionOptions<Item, Item>,
  "char" | "findSuggestionMatch" | "allow" | "shouldShow"
> {
  return {
    char: trigger,
    findSuggestionMatch: createFindSuggestionMatch(trigger),
    allow: ({ state }) => isSuggestionAllowed(state),
    shouldShow: ({ editor, transaction }) => {
      if (!editor.view.hasFocus()) return false;
      const wasActive = pluginKey.getState(editor.state)?.active === true;
      return wasActive || isTypingTransaction(transaction);
    },
  };
}
