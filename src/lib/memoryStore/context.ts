import { getContext, hasContext, setContext } from "svelte";
import { plainMemoryStore } from "./plain";
import { sealedMakerStore } from "./sealedMaker";
import type { MemoryStore } from "./types";

const KEY = Symbol("memory-store");

export function setMemoryStore(store: MemoryStore) {
  setContext(KEY, store);
}

export function onProtectedRoute(): boolean {
  return (
    typeof location !== "undefined" && location.pathname.startsWith("/vault/")
  );
}

export function memoryStore(): MemoryStore {
  if (hasContext(KEY)) return getContext<MemoryStore>(KEY);
  return onProtectedRoute() ? sealedMakerStore("/") : plainMemoryStore;
}
