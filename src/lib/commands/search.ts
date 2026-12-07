import { invoke } from "@tauri-apps/api/core";
import type { Block, BlockMatch, Memory, ParsedSearchText } from "$lib/types";

export type SearchedMemory = Memory & {
  score: number;
  match_sources: string[];
};

export type SearchResponse = {
  /** Every result's id, in order; the grid lays them out from the library index. */
  ids: string[];
  /** Card rows of the first results (`RESULT_CARDS` in Rust), in the same order. */
  memories: SearchedMemory[];
  blocks: BlockMatch[];
  semantic_pending: boolean;
  semanticRevision: number;
};

export type ResolvedSearchText = {
  blocks: Block[];
  draft: string;
};

export async function searchMemories(
  blocks: Block[],
  limit?: number,
  spaceId?: string,
): Promise<SearchResponse> {
  const { semanticSearch } = await import("$lib/runes/semanticSearch.svelte");
  const listening = await semanticSearch.listen();
  const semanticRevision = semanticSearch.revision;
  const response = await invoke<Omit<SearchResponse, "semanticRevision">>(
    "search_memories",
    { blocks, limit, spaceId },
  );
  if (response.semantic_pending && !listening) semanticSearch.retryPending();
  return { ...response, semanticRevision };
}

/** Lets Rust embed the words being typed while the field waits out its debounce. */
export function prepareSearchText(text: string) {
  void invoke("prepare_search_text", { text }).catch(() => {});
}

export const PARTIAL_DATE_ERROR = "Not a complete date yet";

function flagPartialDates(parsed: ParsedSearchText): ParsedSearchText {
  return {
    ...parsed,
    blocks: parsed.blocks.map(item =>
      item.block.kind === "date" && item.reading === null && !item.error
        ? { ...item, error: PARTIAL_DATE_ERROR }
        : item,
    ),
  };
}

export async function parseSearchText(text: string): Promise<ParsedSearchText> {
  return flagPartialDates(await invoke("parse_search_text", { text }));
}

export async function resolveSearchText(
  text: string,
): Promise<ResolvedSearchText> {
  if (!text.trim()) return { blocks: [], draft: "" };
  const parsed = await parseSearchText(text);
  return {
    blocks: parsed.blocks.filter(item => !item.error).map(item => item.block),
    draft: parsed.rest,
  };
}
