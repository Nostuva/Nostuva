import { invoke } from "@tauri-apps/api/core";
import type { Block, Memory } from "$lib/types";

export type PinnedSpaceDate = {
  block_index: number;
  from_ms: number;
  to_ms: number;
};

export type AutomaticSpaceQuery = {
  blocks: Block[];
  color?: string | null;
  pinned_dates?: PinnedSpaceDate[];
};

export type AutomaticSpaceSummary = {
  space_id: string;
  slug: string;
  query: AutomaticSpaceQuery;
  memory_count: number;
};

export type SpaceQueryPreview = {
  query: AutomaticSpaceQuery;
  memory_ids: string[];
  memories: Memory[];
  joining: string[];
  leaving: string[];
  hand_added: string[];
  found_by_meaning: string[];
};

export type RemovedSpaceMemory = {
  memory_id: string;
  title: string | null;
  memory_type: string | null;
  available: boolean;
};

export function saveSearchAsSpace(
  query: AutomaticSpaceQuery,
  name?: string,
): Promise<AutomaticSpaceSummary> {
  return invoke("save_search_as_space", { name, query });
}

export function previewSpaceQuery(
  spaceId: string,
  query: AutomaticSpaceQuery,
  restoredMemoryIds: string[] = [],
): Promise<SpaceQueryPreview> {
  return invoke("preview_space_query", { spaceId, query, restoredMemoryIds });
}

export function updateSpaceQuery(
  spaceId: string,
  query: AutomaticSpaceQuery,
  restoredMemoryIds: string[] = [],
): Promise<AutomaticSpaceQuery> {
  return invoke("update_space_query", { spaceId, query, restoredMemoryIds });
}

export function addSpaceMemoriesByHand(
  spaceId: string,
  memoryIds: string[],
): Promise<void> {
  return invoke("add_space_memories_by_hand", { spaceId, memoryIds });
}

export function removeSpaceMemoriesByHand(
  spaceId: string,
  memoryIds: string[],
): Promise<void> {
  return invoke("remove_space_memories_by_hand", { spaceId, memoryIds });
}

export function listRemovedSpaceMemories(
  spaceId: string,
): Promise<RemovedSpaceMemory[]> {
  return invoke("list_removed_space_memories", { spaceId });
}

export function restoreRemovedSpaceMemory(
  spaceId: string,
  memoryId: string,
): Promise<void> {
  return invoke("restore_removed_space_memory", { spaceId, memoryId });
}

export function refreshAutomaticSpaces(): Promise<void> {
  return invoke("refresh_automatic_spaces");
}
