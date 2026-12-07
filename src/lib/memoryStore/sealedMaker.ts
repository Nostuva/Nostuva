import { protectedAllows } from "./decisions";
import { protectedSeenStore } from "./protectedSeen";
import type { MemoryStore } from "./types";

function refused(): Promise<never> {
  return Promise.reject(
    new Error(
      "Nothing is written from a protected maker except its sealed create",
    ),
  );
}

export function sealedMakerStore(home: string): MemoryStore {
  return {
    sealed: true,
    home,
    allows: protectedAllows,
    saveTiming: { debounceMs: 3000, maxDirtyMs: 20000 },
    writer: { write: refused },
    tags: {
      attach: refused,
      detach: refused,
      removeFromRow: refused,
      suggest: async () => [],
      color: async () => null,
    },
    counters: {
      increment: refused,
      adjustDay: refused,
      setDayNote: refused,
      updateMeta: refused,
      setKind: refused,
      setContinueAsSince: refused,
      convertDue: refused,
    },
    media: {
      bindVideo: () => () => {},
      audio: refused,
    },
    links: {
      read: refused,
      update: refused,
      capture: refused,
      canFetchDetails: async () => false,
      fetchDetails: refused,
    },
    files: {
      saveCopy: refused,
      saveExport: refused,
      openOutside: refused,
      reveal: refused,
      share: refused,
      mediaDetails: refused,
      removeMetadata: refused,
    },
    refresh: async () => {},
    setPinned: refused,
    setDate: refused,
    embedFile: refused,
    trash: refused,
    seenStore: protectedSeenStore,
    markPicker() {},
  };
}
