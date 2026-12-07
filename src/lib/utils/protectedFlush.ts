interface ProtectedFlush {
  spaceId: string;
  flush: () => Promise<boolean>;
}

const pending = new Map<symbol, ProtectedFlush>();

export function registerProtectedFlush(
  spaceId: string,
  flush: () => Promise<boolean>,
): () => void {
  const key = Symbol(spaceId);
  pending.set(key, { spaceId, flush });
  return function unregister() {
    pending.delete(key);
  };
}

export async function flushProtectedEdits(
  spaceIds?: readonly string[],
): Promise<boolean> {
  const tasks = [...pending.values()]
    .filter(entry => !spaceIds || spaceIds.includes(entry.spaceId))
    .map(entry => Promise.resolve().then(entry.flush));
  if (tasks.length === 0) return true;
  let deadline: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      Promise.allSettled(tasks).then(results =>
        results.every(result => result.status === "fulfilled" && result.value),
      ),
      new Promise<boolean>(resolve => {
        deadline = setTimeout(() => resolve(false), 1500);
      }),
    ]);
  } finally {
    clearTimeout(deadline);
  }
}
