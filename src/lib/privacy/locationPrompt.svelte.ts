import type { LocationChoice } from "$lib/commands/privacy";

export interface LocationAnswer {
  choice: LocationChoice;
  remember: boolean;
}

interface PendingPrompt {
  count: number;
  settle: (answer: LocationAnswer | null) => void;
}

function createLocationPrompt() {
  let pending = $state<PendingPrompt | null>(null);
  let queue: Promise<unknown> = Promise.resolve();

  function ask(
    count: number,
    signal?: AbortSignal,
  ): Promise<LocationAnswer | null> {
    if (signal?.aborted) return Promise.resolve(null);
    let resolveAnswer: (answer: LocationAnswer | null) => void;
    const answer = new Promise<LocationAnswer | null>(resolve => {
      resolveAnswer = resolve;
    });
    function settle(choice: LocationAnswer | null) {
      if (pending?.settle === settle) pending = null;
      signal?.removeEventListener("abort", cancel);
      resolveAnswer(choice);
    }
    function cancel() {
      settle(null);
    }
    signal?.addEventListener("abort", cancel, { once: true });
    queue = queue.then(() => {
      if (!signal?.aborted) pending = { count, settle };
      return answer;
    });
    return answer;
  }

  return {
    get pending() {
      return pending;
    },
    ask,
    answer(choice: LocationChoice, remember: boolean) {
      pending?.settle({ choice, remember });
    },
    dismiss() {
      pending?.settle(null);
    },
  };
}

export const locationPrompt = createLocationPrompt();
