import type { TagChange } from "./tagSync";

export interface MemoryTagStore {
  attach(memoryId: string, names: string[]): Promise<void>;
  detach(memoryId: string, names: string[]): Promise<void>;
}

interface TagBindingOptions {
  memoryId: string;
  store: MemoryTagStore;
  onApplied: () => void;
  onError: (error: unknown) => void;
}

export function createTagBinding({
  memoryId,
  store,
  onApplied,
  onError,
}: TagBindingOptions) {
  let queue: Promise<void> = Promise.resolve();

  return (change: TagChange): Promise<void> => {
    queue = queue
      .then(async () => {
        if (change.added.length > 0) await store.attach(memoryId, change.added);
        if (change.removed.length > 0) {
          await store.detach(memoryId, change.removed);
        }
        onApplied();
      })
      .catch(onError);
    return queue;
  };
}
