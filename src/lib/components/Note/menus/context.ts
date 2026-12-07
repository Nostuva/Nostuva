import type { EditorState } from "@tiptap/pm/state";

const BLOCKED_PARENTS = new Set(["codeBlock"]);
const BLOCKED_MARKS = new Set(["code"]);

export function isSuggestionAllowed(state: EditorState): boolean {
  const { $from } = state.selection;
  if (BLOCKED_PARENTS.has($from.parent.type.name)) return false;
  return !$from.marks().some(mark => BLOCKED_MARKS.has(mark.type.name));
}
