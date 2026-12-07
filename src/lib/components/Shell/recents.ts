import { passwordDraftFrom } from "../../search/blocks";

export const RECENT_SEARCH_LIMIT = 8;
const MIN_LENGTH = 2;

function canRemember(query: string): boolean {
  return (
    query.length >= MIN_LENGTH &&
    !passwordDraftFrom(query) &&
    !query.startsWith(">")
  );
}

export function rememberSearch(
  recents: string[],
  query: string,
  limit = RECENT_SEARCH_LIMIT,
): string[] {
  const clean = query.trim();
  if (!canRemember(clean)) return recents;
  return [clean, ...recents.filter(entry => entry !== clean)].slice(0, limit);
}

export function parseRecents(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter((entry): entry is string => typeof entry === "string")
    .map(entry => entry.trim())
    .filter(canRemember)
    .slice(0, RECENT_SEARCH_LIMIT);
}
