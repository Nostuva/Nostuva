import { invoke } from "@tauri-apps/api/core";
import type { UiPreferenceKey, UiPreferences } from "$lib/types/uiPreferences";

export async function getUiPreferences(): Promise<UiPreferences | null> {
  try {
    return await invoke<UiPreferences>("get_ui_preferences");
  } catch (error) {
    if (error === "ui_preferences_not_initialized") return null;
    throw error;
  }
}

export function initializeUiPreferences(
  legacy: Record<string, string | null>,
): Promise<UiPreferences> {
  return invoke("initialize_ui_preferences", { legacy });
}

export function saveUiPreference<K extends UiPreferenceKey>(
  key: K,
  value: UiPreferences[K],
): Promise<UiPreferences[K]> {
  return invoke("save_ui_preference", { key, value });
}
