import {
  getCrashReporting,
  setCrashReporting,
} from "$lib/commands/diagnostics";
import { notice } from "$runes";
import { errorDetails } from "$lib/utils/errorDetails";
import { saveFeedback } from "./saveFeedback.svelte";
import { SETTING_IDS } from "./catalog";

function createCrashReporting() {
  let enabled = $state(false);
  let loaded: Promise<void> | null = null;
  let queue = Promise.resolve();

  async function read() {
    try {
      enabled = await getCrashReporting();
    } catch (error) {
      notice.error("Couldn't read crash reporting", errorDetails(error));
    }
  }

  function load() {
    loaded ??= read();
    return loaded;
  }

  function set(value: boolean) {
    const run = queue.then(async () => {
      await saveFeedback.track(SETTING_IDS.sendCrashReports, async () => {
        try {
          enabled = await setCrashReporting(value);
          return enabled === value;
        } catch (error) {
          notice.error("Couldn't save crash reporting", errorDetails(error));
          await read();
          return false;
        }
      });
    });
    queue = run.catch(() => {});
    return run;
  }

  return {
    get enabled() {
      return enabled;
    },
    load,
    set,
  };
}

export const crashReporting = createCrashReporting();
