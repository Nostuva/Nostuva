import { error as logError, warn } from "@tauri-apps/plugin-log";
import {
  getUiPreferences,
  initializeUiPreferences,
  saveUiPreference,
} from "$lib/commands/uiPreferences";
import type { UiPreferenceKey, UiPreferences } from "$lib/types/uiPreferences";
import { createUiPreferencePersistence } from "$lib/utils/uiPreferencePersistence";
import { notice } from "./activity.svelte";

let values = $state.raw<UiPreferences | null>(null);
let loadError = $state<string | null>(null);

const persistence = createUiPreferencePersistence({
  storage: () => window.localStorage,
  read: getUiPreferences,
  initialize: initializeUiPreferences,
  save: saveUiPreference,
  changed(next) {
    values = next;
  },
  failed(_key, error) {
    void logError(`App preference could not be saved: ${String(error)}`);
    notice.error("Couldn't save your preferences", String(error), {
      label: "Retry",
      run: persistence.retry,
    });
  },
  cleanupFailed(error) {
    void warn(
      `Old app preference cleanup will retry next startup: ${String(error)}`,
    );
  },
});

export async function loadUiPreferences() {
  loadError = null;
  try {
    await persistence.load();
  } catch (error) {
    loadError = "Couldn't load your app preferences.";
    throw error;
  }
}

export const uiPreferences = {
  get ready() {
    return values !== null;
  },
  get error() {
    return loadError;
  },
  get<K extends UiPreferenceKey>(key: K): UiPreferences[K] {
    if (!values) throw new Error("App preferences have not been loaded");
    return values[key];
  },
  set<K extends UiPreferenceKey>(key: K, value: UiPreferences[K]) {
    if (Object.is(persistence.snapshot()[key], value)) return;
    persistence.set(key, value);
  },
  flush: persistence.flush,
};
