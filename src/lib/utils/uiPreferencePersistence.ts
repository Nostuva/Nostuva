import {
  LEGACY_UI_PREFERENCE_KEYS,
  type UiPreferenceKey,
  type UiPreferences,
} from "../types/uiPreferences";

type PreferenceStorage = Pick<Storage, "getItem" | "removeItem">;

export interface UiPreferencePersistenceDependencies {
  storage(): PreferenceStorage;
  read(): Promise<UiPreferences | null>;
  initialize(legacy: Record<string, string | null>): Promise<UiPreferences>;
  save<K extends UiPreferenceKey>(
    key: K,
    value: UiPreferences[K],
  ): Promise<UiPreferences[K]>;
  changed(preferences: UiPreferences): void;
  failed(key: UiPreferenceKey, error: unknown): void;
  cleanupFailed(error: unknown): void;
  debounceMs?: number;
}

export function createUiPreferencePersistence(
  dependencies: UiPreferencePersistenceDependencies,
) {
  let current: UiPreferences | undefined;
  let initializing: Promise<void> | undefined;
  let legacy: Record<string, string | null> | undefined;
  let queue = Promise.resolve();
  const revisions = new Map<UiPreferenceKey, number>();
  const failures = new Map<UiPreferenceKey, unknown>();
  let posterTimer: ReturnType<typeof setTimeout> | undefined;
  let posterWrite:
    { value: UiPreferences["posterFailures"]; revision: number } | undefined;

  function snapshot(): UiPreferences {
    if (!current) throw new Error("App preferences have not been loaded");
    return current;
  }

  function publish(next: UiPreferences) {
    current = next;
    dependencies.changed(next);
  }

  function enqueue<K extends UiPreferenceKey>(
    key: K,
    value: UiPreferences[K],
    revision: number,
  ) {
    const payload = structuredClone(value);
    queue = queue.then(async () => {
      try {
        const committed = await dependencies.save(key, payload);
        failures.delete(key);
        if (revisions.get(key) === revision) {
          publish({ ...snapshot(), [key]: structuredClone(committed) });
        }
      } catch (error) {
        failures.set(key, error);
        dependencies.failed(key, error);
      }
    });
  }

  function flushPoster() {
    if (posterTimer !== undefined) clearTimeout(posterTimer);
    posterTimer = undefined;
    if (!posterWrite) return;
    const pending = posterWrite;
    posterWrite = undefined;
    enqueue("posterFailures", pending.value, pending.revision);
  }

  async function flush() {
    flushPoster();
    await queue;
    if (failures.size)
      throw new Error("Some app preferences have not been saved");
  }

  async function load() {
    if (current) return;
    if (initializing) return initializing;
    initializing = (async () => {
      let native = await dependencies.read();
      if (!native) {
        if (!legacy) {
          const storage = dependencies.storage();
          legacy = Object.fromEntries(
            Object.values(LEGACY_UI_PREFERENCE_KEYS).map(key => {
              const raw = storage.getItem(key);
              return [
                key,
                raw !== null && raw.length <= 1_048_576 ? raw : null,
              ];
            }),
          );
        }
        native = await dependencies.initialize(legacy);
      }
      try {
        const storage = dependencies.storage();
        for (const key of Object.values(LEGACY_UI_PREFERENCE_KEYS)) {
          storage.removeItem(key);
        }
      } catch (error) {
        dependencies.cleanupFailed(error);
      }
      publish(structuredClone(native));
    })();
    try {
      await initializing;
    } finally {
      initializing = undefined;
    }
  }

  function set<K extends UiPreferenceKey>(key: K, value: UiPreferences[K]) {
    const next = structuredClone(value);
    const revision = (revisions.get(key) ?? 0) + 1;
    revisions.set(key, revision);
    publish({ ...snapshot(), [key]: next });
    if (key === "posterFailures") {
      posterWrite = {
        value: next as UiPreferences["posterFailures"],
        revision,
      };
      if (posterTimer !== undefined) clearTimeout(posterTimer);
      posterTimer = setTimeout(flushPoster, dependencies.debounceMs ?? 250);
    } else {
      enqueue(key, next, revision);
    }
  }

  async function retry() {
    for (const key of [...failures.keys()]) {
      enqueue(key, snapshot()[key], revisions.get(key) ?? 0);
    }
    await flush();
  }

  return { load, snapshot, set, flush, retry };
}
