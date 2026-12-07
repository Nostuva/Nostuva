import { VideoDecodeError } from "./videoDecodeError";
import type { UiPosterFailure } from "$lib/types/uiPreferences";

const REMEMBER_FOR_MS = 14 * 24 * 60 * 60 * 1000;
const STRIKES_TO_GIVE_UP = 2;
const MAX_REMEMBERED = 2000;

interface FailureStore {
  read(): Record<string, UiPosterFailure>;
  write(failures: Record<string, UiPosterFailure>): void;
}

export interface PosterFailures {
  gaveUp(key: string): boolean;
  record(key: string, error: unknown): void;
  forget(key: string): void;
}

export function createPosterFailures(
  store: FailureStore,
  now: () => number = Date.now,
): PosterFailures {
  function load(): Map<string, UiPosterFailure> {
    return new Map(
      Object.entries(store.read()).filter(
        ([, failure]) => now() - failure.at < REMEMBER_FOR_MS,
      ),
    );
  }

  function save(failures: Map<string, UiPosterFailure>) {
    const newest = [...failures].sort((a, b) => b[1].at - a[1].at);
    store.write(Object.fromEntries(newest.slice(0, MAX_REMEMBERED)));
  }

  return {
    gaveUp(key) {
      return (load().get(key)?.strikes ?? 0) >= STRIKES_TO_GIVE_UP;
    },
    record(key, error) {
      const failures = load();
      const previous = failures.get(key)?.strikes ?? 0;
      const strikes =
        error instanceof VideoDecodeError ? STRIKES_TO_GIVE_UP : previous + 1;
      failures.set(key, { at: now(), strikes });
      save(failures);
    },
    forget(key) {
      const failures = load();
      if (failures.delete(key)) save(failures);
    },
  };
}
