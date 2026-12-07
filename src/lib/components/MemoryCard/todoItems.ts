import type { JSONContent } from "@tiptap/core";

import { maskVeilsInJson } from "../Note/extensions/veil/preview";
import { chipPlainText } from "../Note/menus/chipText";
import type { TodoItem } from "../cards/TodoMemory.svelte";

type TodoState = TodoItem["state"];

const TASK_STATES: Record<string, TodoState> = {
  completed: "done",
  canceled: "cancelled",
  pending: "open",
};

function plainText(node: JSONContent): string {
  if (node.text) return node.text;
  const chip = chipPlainText(node);
  if (chip !== null) return chip;
  return (node.content ?? []).map(plainText).join("");
}

function stateOf(item: JSONContent): TodoState {
  const named = TASK_STATES[item.attrs?.state];
  if (named) return named;
  return item.attrs?.checked ? "done" : "open";
}

function reasonOf(item: JSONContent): string | undefined {
  const comment = item.attrs?.comment;
  if (typeof comment !== "string") return undefined;
  return comment.trim() || undefined;
}

function toTodoItem(item: JSONContent): TodoItem {
  const state = stateOf(item);
  const reason = state === "cancelled" ? reasonOf(item) : undefined;
  const text = plainText(item).trim();
  return reason ? { text, state, reason } : { text, state };
}

function isBlank(node: JSONContent): boolean {
  return node.type === "paragraph" && plainText(node).trim() === "";
}

export function todoItemsOf(body: string | undefined): TodoItem[] | null {
  if (!body) return null;
  let doc: JSONContent;
  try {
    doc = maskVeilsInJson(JSON.parse(body));
  } catch {
    return null;
  }
  const first = (doc.content ?? []).find(node => !isBlank(node));
  if (first?.type !== "taskList") return null;
  const items = (first.content ?? []).map(toTodoItem).filter(item => item.text);
  return items.length > 0 ? items : null;
}
