export const PREFETCH_MAX_BYTES = 20_000_000;
export const PREFETCH_MAX_ENTRIES = 2;
export const PREFETCH_TTL_MS = 30_000;
export const HOVER_DWELL_MS = 150;

export function withinPrefetchBudget(size: number | undefined): boolean {
  return size !== undefined && size > 0 && size <= PREFETCH_MAX_BYTES;
}

export function oldestOverflow<K>(keys: Iterable<K>, limit: number): K[] {
  const ordered = [...keys];
  return ordered.slice(0, Math.max(0, ordered.length - limit));
}

export function createDwell(delayMs: number, action: () => void) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return {
    start() {
      if (timer !== undefined) return;
      timer = setTimeout(() => {
        timer = undefined;
        action();
      }, delayMs);
    },
    cancel() {
      clearTimeout(timer);
      timer = undefined;
    },
  };
}
