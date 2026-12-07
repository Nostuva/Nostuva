import {
  clearOpenrouterApiKey,
  DEFAULT_SETTINGS,
  getEnrichmentSettings,
  saveEnrichmentSettings,
  type EnrichmentSettings,
} from "$commands";
import { notice } from "$runes";
import { errorDetails } from "$lib/utils/errorDetails";
import { saveFeedback } from "./saveFeedback.svelte";

function createEnrichmentSettings() {
  let value = $state<EnrichmentSettings>(DEFAULT_SETTINGS);
  let hasKey = $state(false);
  let cloudPause = $state<string | null>(null);
  let loaded = $state(false);
  /** Bumps when stored settings change, for views that read derived state from Rust. */
  let version = $state(0);
  let loading: Promise<void> | null = null;
  let queue: Promise<unknown> = Promise.resolve();

  async function read() {
    try {
      const { has_openrouter_key, cloud_pause, ...settings } =
        await getEnrichmentSettings();
      value = settings;
      hasKey = has_openrouter_key;
      cloudPause = cloud_pause;
      version += 1;
    } catch {
      value = DEFAULT_SETTINGS;
    }
    loaded = true;
  }

  function load() {
    loading ??= read();
    return loading;
  }

  function save(next: EnrichmentSettings, apiKey: string) {
    const run = queue.then(async () => {
      try {
        await saveEnrichmentSettings({
          ...next,
          cloud_ai: { ...next.cloud_ai, api_key: apiKey || undefined },
        });
        if (apiKey) hasKey = true;
        cloudPause = null;
        version += 1;
        return true;
      } catch (error) {
        notice.error("Couldn't save settings", errorDetails(error));
        await read();
        return false;
      }
    });
    queue = run;
    return run;
  }

  function change(id: string, next: EnrichmentSettings, apiKey = "") {
    value = next;
    return saveFeedback.track(id, () => save(next, apiKey));
  }

  async function removeKey() {
    try {
      await clearOpenrouterApiKey();
      hasKey = false;
      notice.silent("API key removed");
    } catch (error) {
      notice.error("Couldn't remove the key", errorDetails(error), {
        label: "Retry",
        run: removeKey,
      });
    }
  }

  function reload() {
    loading = read();
    return loading;
  }

  return {
    get value() {
      return value;
    },
    get hasKey() {
      return hasKey;
    },
    get cloudPause() {
      return cloudPause;
    },
    get loaded() {
      return loaded;
    },
    get version() {
      return version;
    },
    load,
    reload,
    change,
    removeKey,
  };
}

export const enrichmentSettings = createEnrichmentSettings();
