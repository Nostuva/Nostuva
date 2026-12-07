const WORD_CHAR = /[\p{L}\p{M}\p{N}'’]/u;
const APOSTROPHE = /['’]/u;

export function wordAt(text: string, offset: number) {
  let from = offset;
  let to = offset;
  while (from > 0 && WORD_CHAR.test(text[from - 1])) from -= 1;
  while (to < text.length && WORD_CHAR.test(text[to])) to += 1;
  while (from < to && APOSTROPHE.test(text[from])) from += 1;
  while (to > from && APOSTROPHE.test(text[to - 1])) to -= 1;
  const word = text.slice(from, to);
  return /\p{L}/u.test(word) ? { from, to, word } : null;
}

export function matchApostrophes(typed: string, suggestion: string) {
  if (typed.includes("’") && typed.includes("'")) return suggestion;
  if (typed.includes("’")) return suggestion.replaceAll("'", "’");
  if (typed.includes("'")) return suggestion.replaceAll("’", "'");
  return suggestion;
}
