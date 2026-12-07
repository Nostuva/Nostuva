const SAVED_VISIBLE_MS = 1600;

function createSaveFeedback() {
  let saved = $state<Record<string, true>>({});
  let busy = $state<Record<string, true>>({});
  const timers = new Map<string, ReturnType<typeof setTimeout>>();

  function markSaved(id: string) {
    clearTimeout(timers.get(id));
    saved[id] = true;
    timers.set(
      id,
      setTimeout(() => {
        delete saved[id];
        timers.delete(id);
      }, SAVED_VISIBLE_MS),
    );
  }

  async function track(id: string, work: () => Promise<boolean>) {
    busy[id] = true;
    delete saved[id];
    try {
      if (await work()) markSaved(id);
    } finally {
      delete busy[id];
    }
  }

  return {
    isSaved(id: string) {
      return saved[id] === true;
    },
    isSaving(id: string) {
      return busy[id] === true;
    },
    track,
  };
}

export const saveFeedback = createSaveFeedback();
