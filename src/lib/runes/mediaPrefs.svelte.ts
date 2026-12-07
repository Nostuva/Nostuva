import { isTauri } from "@tauri-apps/api/core";
import { notice } from "$lib/runes/activity.svelte";
import { load } from "@tauri-apps/plugin-store";

type Preference = "imageLights" | "videoLights" | "cleanCopies";

const values = $state<Record<Preference, boolean>>({
  imageLights: true,
  videoLights: true,
  cleanCopies: true,
});
const keys: Preference[] = ["imageLights", "videoLights", "cleanCopies"];
let ready = $state(!isTauri());
const edited = new Set<Preference>();
let loading: Promise<void> | undefined;
let pending = Promise.resolve();

function openStore() {
  return load("preferences.json", { defaults: {} });
}

export function loadMediaPrefs(): Promise<void> {
  if (!isTauri()) return Promise.resolve();
  return (loading ??= openStore()
    .then(async store => {
      for (const key of keys) {
        const value = await store.get<boolean>(key);
        if (!edited.has(key)) values[key] = value !== false;
      }
      ready = true;
    })
    .catch(error => {
      loading = undefined;
      throw error;
    }));
}

export const mediaPrefs = {
  get ready() {
    return ready;
  },
  get(key: Preference) {
    return values[key];
  },
  async set(key: Preference, value: boolean) {
    edited.add(key);
    const save = pending.then(async () => {
      if (isTauri()) {
        const store = await openStore();
        const previous = await store.get<boolean>(key);
        await store.set(key, value);
        try {
          await store.save();
        } catch (failure) {
          await store.set(key, previous !== false);
          notice.error("Couldn't save your preferences");
          throw failure;
        }
      }
      values[key] = value;
    });
    pending = save.catch(() => {});
    await save;
  },
};
