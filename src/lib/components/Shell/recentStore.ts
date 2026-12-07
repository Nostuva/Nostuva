import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";
import { parseRecents, rememberSearch } from "./recents";

const STORE_FILE = "preferences.json";
const STORE_KEY = "recentSearchesAfterOpen";

let opened: Promise<Store | null> | null = null;
let pendingWrite: Promise<string[]> = Promise.resolve([]);

function open(): Promise<Store | null> {
  opened ??= load(STORE_FILE, { defaults: {}, autoSave: false })
    .then(async store => {
      if (await store.delete("recentSearches")) await store.save();
      return store;
    })
    .catch(() => {
      void warn("Failed to open the recent searches");
      return null;
    });
  return opened;
}

export async function readRecents(): Promise<string[]> {
  await pendingWrite;
  try {
    const store = await open();
    return parseRecents(await store?.get<unknown>(STORE_KEY));
  } catch {
    void warn("Failed to read the recent searches");
    return [];
  }
}

export function rememberRecentSearch(query: string): Promise<string[]> {
  pendingWrite = pendingWrite.then(async () => {
    try {
      const store = await open();
      if (!store) return [];
      const previous = parseRecents(await store.get<unknown>(STORE_KEY));
      const next = rememberSearch(previous, query);
      if (next !== previous) {
        await store.set(STORE_KEY, next);
        await store.save();
      }
      return next;
    } catch {
      void warn("Failed to save the recent searches");
      return [];
    }
  });
  return pendingWrite;
}
