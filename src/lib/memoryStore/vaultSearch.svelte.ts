import { sessionSearch } from "$lib/commands";
import type { ProtectedIgnoredFilter } from "$lib/commands/protectedSpaces";
import type { ProtectedMemoryCard } from "$lib/types";

export interface SearchedSpace {
  id: string;
  epoch: number;
}

type Search = typeof sessionSearch;

const SEARCH_DELAY_MS = 150;

export function createVaultSearch(
  initialQuery = "",
  search: Search = sessionSearch,
) {
  let query = $state(initialQuery);
  let space = $state.raw<SearchedSpace | null>(null);
  let hits = $state<ProtectedMemoryCard[] | null>(null);
  let ignoredFilters = $state<ProtectedIgnoredFilter[]>([]);
  let failed = $state(false);
  let token = 0;

  function clear() {
    hits = null;
    ignoredFilters = [];
    failed = false;
  }

  const destroy = $effect.root(() => {
    $effect(() => {
      const text = query.trim();
      const target = space;
      const current = ++token;
      if (!text || !target) {
        clear();
        return;
      }
      const timer = setTimeout(async () => {
        try {
          const found = await search(target.id, text, target.epoch);
          if (current !== token) return;
          hits = found.hits.map(hit => hit.memory);
          ignoredFilters = found.ignored;
          failed = false;
        } catch {
          if (current !== token) return;
          hits = [];
          ignoredFilters = [];
          failed = true;
        }
      }, SEARCH_DELAY_MS);
      return () => {
        token++;
        clearTimeout(timer);
      };
    });
  });

  return {
    get query() {
      return query;
    },
    set query(text: string) {
      query = text;
    },
    get hits() {
      return hits;
    },
    get ignoredFilters() {
      return ignoredFilters;
    },
    get failed() {
      return failed;
    },
    showContentsOf(next: SearchedSpace) {
      if (space && (space.id !== next.id || space.epoch !== next.epoch))
        clear();
      space = { id: next.id, epoch: next.epoch };
    },
    destroy,
  };
}
