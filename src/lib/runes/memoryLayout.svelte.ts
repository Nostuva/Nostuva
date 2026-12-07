import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";
import {
  DEFAULT_MEMORY_LAYOUT,
  parseMemoryLayout,
  type MemoryLayout,
} from "$lib/utils/memoryLayout";

const STORE_FILE = "preferences.json";
const STORE_KEY = "memoryLayout";

let store: Store | null = null;
let loading: Promise<void> | null = null;
let current = $state<MemoryLayout>(DEFAULT_MEMORY_LAYOUT);

async function openStore() {
  try {
    store = await load(STORE_FILE, { defaults: {}, autoSave: false });
    current = parseMemoryLayout(await store.get<string>(STORE_KEY));
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to read the layout preference: ${message}`);
  }
}

export function loadMemoryLayout(): Promise<void> {
  loading ??= openStore();
  return loading;
}

export const memoryLayout = {
  get current() {
    return current;
  },

  async set(layout: MemoryLayout) {
    current = layout;
    try {
      await store?.set(STORE_KEY, layout);
      await store?.save();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      void warn(`Failed to save the layout preference: ${message}`);
    }
  },
};
