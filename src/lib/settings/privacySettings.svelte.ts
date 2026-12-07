import {
  DEFAULT_PRIVACY_SETTINGS,
  getPrivacySettings,
  savePrivacySettings,
  type PrivacySettings,
} from "$lib/commands/privacy";
import { notice } from "$runes";
import { errorDetails } from "$lib/utils/errorDetails";
import { saveFeedback } from "./saveFeedback.svelte";

function createPrivacySettings() {
  let value = $state<PrivacySettings>(DEFAULT_PRIVACY_SETTINGS);
  let loading: Promise<void> | null = null;
  let queue: Promise<unknown> = Promise.resolve();

  async function read() {
    try {
      value = await getPrivacySettings();
    } catch (error) {
      notice.error("Couldn't read the privacy settings", errorDetails(error));
    }
  }

  function load() {
    loading ??= read();
    return loading;
  }

  function adopt(next: PrivacySettings) {
    value = next;
  }

  function change(id: string, next: PrivacySettings) {
    value = next;
    return saveFeedback.track(id, () => {
      const run = queue.then(async () => {
        try {
          await savePrivacySettings(next);
          return true;
        } catch (error) {
          notice.error("Couldn't save the setting", errorDetails(error));
          await read();
          return false;
        }
      });
      queue = run;
      return run;
    });
  }

  return {
    get value() {
      return value;
    },
    load,
    adopt,
    change,
  };
}

export const privacySettings = createPrivacySettings();
