import type { ResolvedPos } from "@tiptap/pm/model";
import type { SuggestionMatch } from "@tiptap/suggestion";

export type TriggerChar = "/" | "@" | "#";

export interface TriggerMatch {
  index: number;
  query: string;
}

const OPENERS = new Set(["(", "[", "{", "<", '"', "'", "“", "‘", "«", "„"]);

export const ATOM_PLACEHOLDER = "\uFFFC";

const MONTH_NAMES = [
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
];

const MAX_DATE_WORDS = 3;
const DATE_NUMBER = /^[\d.-]+$/;

function isDateWord(word: string): boolean {
  return (
    DATE_NUMBER.test(word) ||
    (word !== "" && MONTH_NAMES.some(month => month.startsWith(word)))
  );
}

export function isDateQuery(query: string): boolean {
  const words = query.replace(/ $/, "").split(" ");
  return words.length <= MAX_DATE_WORDS && words.every(isDateWord);
}

export function isTriggerPrefix(previous: string | undefined): boolean {
  if (previous === undefined || previous === "") return true;
  return /\s/.test(previous) || OPENERS.has(previous);
}

export function findTriggerMatch(
  textBeforeCaret: string,
  trigger: TriggerChar,
): TriggerMatch | null {
  const index = textBeforeCaret.lastIndexOf(trigger);
  if (index === -1) return null;

  const query = textBeforeCaret.slice(index + 1);
  if (/\s/.test(query) && !(trigger === "@" && isDateQuery(query))) return null;
  if (!isTriggerPrefix(textBeforeCaret[index - 1])) return null;

  return { index, query };
}

const HARD_BREAK = "hardBreak";

export function textBeforeCaret($position: ResolvedPos): string {
  return $position.parent.textBetween(
    0,
    $position.parentOffset,
    undefined,
    leaf => (leaf.type.name === HARD_BREAK ? "\n" : ATOM_PLACEHOLDER),
  );
}

export function createFindSuggestionMatch(trigger: TriggerChar) {
  return ({ $position }: { $position: ResolvedPos }): SuggestionMatch => {
    const textBefore = textBeforeCaret($position);
    const match = findTriggerMatch(textBefore, trigger);
    if (!match) return null;

    return {
      range: { from: $position.start() + match.index, to: $position.pos },
      query: match.query,
      text: textBefore.slice(match.index),
    };
  };
}
