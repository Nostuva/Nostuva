import { onProtectedWipe } from "$lib/utils/protectedMedia";
import type { SeenStore } from "$lib/scene/room/seen";

const seen = new Map<string, string>();

const store: SeenStore = {
  getItem: key => seen.get(key) ?? null,
  setItem: (key, value) => void seen.set(key, value),
  removeItem: key => void seen.delete(key),
};

export function protectedSeenStore(): SeenStore {
  return store;
}

export function forgetProtectedSeen() {
  seen.clear();
}

onProtectedWipe(forgetProtectedSeen);
