import { spellingLanguageLabel } from "./spellingLanguage";
import { invoke } from "@tauri-apps/api/core";
import { notice } from "$runes";
import { errorDetails } from "$lib/utils/errorDetails";
import { warn } from "@tauri-apps/plugin-log";

interface SpellingPreferences {
  enabled: boolean;
  language: string;
}
interface SpellingSettings {
  preferences: SpellingPreferences;
  languages: string[];
  can_choose_language: boolean;
}

let value = $state<SpellingSettings>({
  preferences: { enabled: true, language: "device" },
  languages: [],
  can_choose_language: false,
});
let loading: Promise<void> | undefined;
let queue = Promise.resolve();

export const spelling = {
  get enabled() {
    return value.preferences.enabled;
  },
  get language() {
    return value.preferences.language;
  },
  get languages() {
    return value.languages;
  },
  get languageOptions() {
    return [
      { id: "device", label: "Device language" },
      ...value.languages.map(id => ({
        id,
        label: spellingLanguageLabel(id),
      })),
    ];
  },
  get canChooseLanguage() {
    return value.can_choose_language;
  },
  load() {
    loading ??= invoke<SpellingSettings>("get_spelling_settings")
      .then(result => {
        value = result;
      })
      .catch(error => {
        loading = undefined;
        void warn(`Cannot load spelling settings: ${String(error)}`);
      });
    return loading;
  },
  set(patch: Partial<SpellingPreferences>) {
    const run = queue.then(async () => {
      try {
        value = await invoke<SpellingSettings>("set_spelling_settings", {
          preferences: { ...value.preferences, ...patch },
        });
        return true;
      } catch (error) {
        notice.error("Couldn't save spell check", errorDetails(error));
        return false;
      }
    });
    queue = run.then(() => {});
    return run;
  },
};
