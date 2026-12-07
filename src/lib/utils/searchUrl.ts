import { blockText } from "../search/blocks";
import type { Block } from "../types";
import { SEARCH_PARAM, searchToken } from "./searchQuery";

export const SPACE_PARAM = "space";

export function buildSearchUrl(
  blocks: Block[],
  spaceSlug?: string | null,
): string {
  const params = new URLSearchParams();
  if (spaceSlug) params.set(SPACE_PARAM, spaceSlug);
  if (blocks.length > 0)
    params.set(SEARCH_PARAM, searchToken(blocks.map(blockText)));
  const queryString = params.toString();
  return queryString ? `/?${queryString}` : "/";
}
