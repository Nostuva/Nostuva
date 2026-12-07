import { uiPreferences } from "$lib/runes/uiPreferences.svelte";
import type { MotionLevel } from "./types";
import type { UiPreferences } from "$lib/types/uiPreferences";

const preferenceKeys = {
  enabled: "sceneEnabled",
  motion: "sceneMotion",
} as const;

export const sceneSettings = {
  get enabled() {
    return uiPreferences.get("sceneEnabled");
  },
  get motion() {
    return uiPreferences.get("sceneMotion");
  },
  async setMode(mode: MotionLevel | "off") {
    if (mode !== "off") uiPreferences.set("sceneMotion", mode);
    uiPreferences.set("sceneEnabled", mode !== "off");
    await uiPreferences.flush();
  },
  async set<K extends keyof typeof preferenceKeys>(
    key: K,
    value: UiPreferences[(typeof preferenceKeys)[K]],
  ) {
    uiPreferences.set(preferenceKeys[key], value);
    await uiPreferences.flush();
  },
};
