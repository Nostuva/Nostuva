import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";

const STORE_FILE = "preferences.json";
const STORE_KEY = "lastBackupAt";

let store: Store | null = null;
let loading: Promise<void> | null = null;
let current = $state<number | null>(null);

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function openStore() {
  try {
    store = await load(STORE_FILE, { defaults: {}, autoSave: false });
    const saved = await store.get<number>(STORE_KEY);
    current = typeof saved === "number" ? saved : null;
  } catch (error) {
    void warn(`Failed to read the last backup time: ${messageOf(error)}`);
  }
}

export function loadLastBackup(): Promise<void> {
  loading ??= openStore();
  return loading;
}

export const lastBackup = {
  get current() {
    return current;
  },

  async record(timestamp: number) {
    current = timestamp;
    try {
      await store?.set(STORE_KEY, timestamp);
      await store?.save();
    } catch (error) {
      void warn(`Failed to save the last backup time: ${messageOf(error)}`);
    }
  },
};
