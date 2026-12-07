import { listen } from "@tauri-apps/api/event";
import { getEnrichmentStatus, type EnrichmentStats } from "$commands";

const REFRESH_DELAY_MS = 400;

function createAnalysisStats() {
  let value = $state<EnrichmentStats | null>(null);
  let settled = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function refresh() {
    try {
      value = await getEnrichmentStatus();
    } catch {
      value = null;
    }
    settled = true;
  }

  function refreshSoon() {
    clearTimeout(timer);
    timer = setTimeout(() => void refresh(), REFRESH_DELAY_MS);
  }

  async function attach(): Promise<() => void> {
    const unlisten = await listen("enrichment:progress", refreshSoon);
    await refresh();
    return () => {
      clearTimeout(timer);
      unlisten();
    };
  }

  return {
    get value() {
      return value;
    },
    get settled() {
      return settled;
    },
    refresh,
    attach,
  };
}

export const analysisStats = createAnalysisStats();
