const inFlight = new Set<Promise<unknown>>();

export function trackMemoryWrite<T>(write: Promise<T>): Promise<T> {
  inFlight.add(write);
  const forget = () => inFlight.delete(write);
  write.then(forget, forget);
  return write;
}

export async function settleMemoryWrites() {
  while (inFlight.size > 0) {
    await Promise.allSettled([...inFlight]);
  }
}
