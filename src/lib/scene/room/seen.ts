interface KeyValueStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

const PREFIX = "nostuva:room-arrival:";

export interface SeenStore extends KeyValueStore {
  removeItem(key: string): void;
}

export function arrivalSeen(
  store: SeenStore | null,
  memoryId: string,
  targetDate: string | null,
): boolean {
  if (!store || !targetDate) return false;
  return store.getItem(PREFIX + memoryId) === targetDate;
}

export function recordArrivalSeen(
  store: SeenStore | null,
  memoryId: string,
  targetDate: string,
): void {
  store?.setItem(PREFIX + memoryId, targetDate);
}

export function forgetArrival(store: SeenStore | null, memoryId: string): void {
  store?.removeItem(PREFIX + memoryId);
}

export function browserSeenStore(): SeenStore | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

const AFTER_PREFIX = "nostuva:room-after:";

export function interludeSeen(
  store: SeenStore | null,
  memoryId: string,
  originDate: string | null,
): boolean {
  if (!store || !originDate) return false;
  return store.getItem(AFTER_PREFIX + memoryId) === originDate;
}

export function recordInterludeSeen(
  store: SeenStore | null,
  memoryId: string,
  originDate: string,
): void {
  store?.setItem(AFTER_PREFIX + memoryId, originDate);
}
