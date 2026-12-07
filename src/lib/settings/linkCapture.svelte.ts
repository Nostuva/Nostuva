import {
  getLinkFetchingEnabled,
  setLinkFetchingEnabled,
} from "$lib/commands/links";
import { notice } from "$runes";
import { errorDetails } from "$lib/utils/errorDetails";
import { saveFeedback } from "./saveFeedback.svelte";
import { SETTING_IDS } from "./catalog";

function createLinkCaptureSettings() {
  let enabled = $state(true);
  let loading: Promise<void> | null = null;
  let queue: Promise<unknown> = Promise.resolve();
  let revision = 0;

  async function read() {
    const current = revision;
    try {
      const value = await getLinkFetchingEnabled();
      if (current === revision) enabled = value;
    } catch (error) {
      notice.error("Couldn't read link settings", errorDetails(error));
    }
  }

  function load() {
    loading ??= read();
    return loading;
  }

  function set(value: boolean) {
    const current = ++revision;
    enabled = value;
    return saveFeedback.track(SETTING_IDS.linkFetching, () => {
      const run = queue.then(async () => {
        try {
          await setLinkFetchingEnabled(value);
          if (current === revision) enabled = value;
          return true;
        } catch (error) {
          notice.error("Couldn't save link settings", errorDetails(error));
          if (current === revision) await read();
          return false;
        }
      });
      queue = run;
      return run;
    });
  }

  return {
    get enabled() {
      return enabled;
    },
    load,
    set,
  };
}

export const linkCaptureSettings = createLinkCaptureSettings();
