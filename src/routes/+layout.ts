import { loadUiPreferences } from "$lib/runes/uiPreferences.svelte";
import { getSpace } from "$lib/db";
import { library } from "$lib/library/library.svelte";
import { resolveSearchText, searchMemories } from "$lib/commands/search";
import { spaceIdForSlug } from "$lib/commands/spaces";
import { loadMemoryLayout } from "$lib/runes/memoryLayout.svelte";
import { loadWritingDefaults } from "$lib/runes/writingDefaults.svelte";
import { denyDeveloperRoute } from "$lib/utils/developerRoutes";
import { dropRowsOlderThan } from "$lib/utils/memoryRows.svelte";
import { urlBlockTexts } from "$lib/utils/searchQuery";
import { error as logError } from "@tauri-apps/plugin-log";
import type { LayoutLoad } from "./$types";
import type { Block, BlockMatch, Memory } from "$lib/types";

export const ssr = false;

/**
 * A search answers with every result's id and card rows for the first ones;
 * the page lays the ids out from the library index and fetches later cards as
 * they come on screen. A scoped
 * search needs only the space's id (`scopeId`, looked up while the text is
 * parsed), never its members. Browsing a space without a query lists its
 * member cards.
 */
async function loadScopedMemories(
  blocks: Block[],
  scopeSlug: string | null,
  scopeId: Promise<string | null> | null,
): Promise<{
  memories: Memory[] | null;
  memoryIds: string[] | null;
  blocks: BlockMatch[];
  spaceId: string | null;
  semantic_pending: boolean;
  semanticRevision: number;
}> {
  if (blocks.length === 0) {
    const space = scopeSlug
      ? await getSpace(scopeSlug).catch(() => null)
      : null;
    return {
      memories: space ? space.memories : null,
      memoryIds: null,
      blocks: [],
      spaceId: space?.id ?? null,
      semantic_pending: false,
      semanticRevision: 0,
    };
  }
  const spaceId = (await scopeId) ?? null;
  const found = await searchMemories(blocks, undefined, spaceId ?? undefined);
  return {
    memories: found.memories,
    memoryIds: found.ids,
    blocks: found.blocks,
    spaceId,
    semantic_pending: found.semantic_pending,
    semanticRevision: found.semanticRevision,
  };
}

let lastHref: string | null = null;
let lastPathname: string | null = null;

/**
 * The plain library lives in `library`, not in this load's data. Every run
 * caused by an invalidation re-reads it, even while a search or Space view
 * shows its own rows, so the palette, peek and detail paging stay current; the
 * run waits for it when the page lays out from its index (the library itself,
 * or search results), so code awaiting `invalidate("memories:list")` sees the
 * change. A navigation back to the dashboard from another page refreshes it
 * without delaying the page; other URL changes (search typing, opening a
 * memory) leave it alone: re-reading a 10,000-memory index on every committed
 * keystroke competed with the search itself.
 */
async function refreshLibrary(
  invalidated: boolean,
  needsIndex: boolean,
  backOnDashboard: boolean,
) {
  if (!library.loaded) {
    if (needsIndex) await library.ensure();
    return;
  }
  if (invalidated) {
    const fresh = library.revalidate();
    if (needsIndex) await fresh;
    return;
  }
  if (backOnDashboard) void library.revalidate();
}

export const load: LayoutLoad = async ({ depends, url }) => {
  denyDeveloperRoute(url.pathname, import.meta.env.DEV);
  depends("memories:list");
  const invalidated = lastHref === url.href;
  lastHref = url.href;
  const backOnDashboard = url.pathname === "/" && lastPathname !== "/";
  lastPathname = url.pathname;

  const memoriesLoadedAt = Date.now();
  const scopeSlug = url.pathname === "/" ? url.searchParams.get("space") : null;
  let searchBlocks: Block[] = [];

  try {
    await loadUiPreferences();
    const typed = urlBlockTexts(url);
    const scopeId =
      scopeSlug && typed.length > 0
        ? spaceIdForSlug(scopeSlug).catch(() => null)
        : null;
    searchBlocks = (await resolveSearchText(typed.join(", "))).blocks;

    const [found] = await Promise.all([
      loadScopedMemories(searchBlocks, scopeSlug, scopeId),
      loadMemoryLayout(),
      loadWritingDefaults(),
    ]);

    await refreshLibrary(
      invalidated,
      found.memories === null || found.memoryIds !== null,
      backOnDashboard,
    );
    dropRowsOlderThan(memoriesLoadedAt);

    return {
      memories: found.memories,
      memoryIds: found.memoryIds,
      memoriesLoadedAt,
      searchBlocks,
      blockMatches: found.blocks,
      semanticPending: found.semantic_pending,
      semanticRevision: found.semanticRevision,
      memoryScopeId: found.spaceId,
      memoryDatabaseError: null,
    };
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    logError(`Failed to load memories: ${message}`);

    return {
      memories: [] as Memory[] | null,
      memoryIds: null as string[] | null,
      memoriesLoadedAt,
      searchBlocks,
      blockMatches: [],
      semanticPending: false,
      semanticRevision: 0,
      memoryScopeId: null,
      memoryDatabaseError: message,
    };
  }
};
