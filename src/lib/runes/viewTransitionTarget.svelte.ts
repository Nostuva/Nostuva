function createViewTransitionTarget() {
  let memoryId = $state<string | null>(null);

  return {
    nameFor(id: string) {
      return memoryId === id ? `memory-${id}` : undefined;
    },
    hold(id: string) {
      memoryId = id;
      return function release() {
        if (memoryId === id) memoryId = null;
      };
    },
  };
}

export const viewTransitionTarget = createViewTransitionTarget();
