const MAX_ROUNDS = 5;

export interface CloseGuard {
  needsWork(): boolean;
  settle(): Promise<boolean>;
}

interface CloseEvent {
  preventDefault(): void;
}

export interface CloseTarget {
  onCloseRequested(
    handler: (event: CloseEvent) => Promise<void> | void,
  ): Promise<() => void>;
  destroy(): Promise<void>;
}

export function createCloseDispatcher(
  target: CloseTarget,
  report: (failure: unknown) => void = () => {},
) {
  const guards = new Set<CloseGuard>();
  let removeNative: (() => void) | null = null;
  let installing: Promise<void> | null = null;

  async function handle(event: CloseEvent) {
    let pending = [...guards].filter(guard => guard.needsWork());
    if (pending.length === 0) return;
    event.preventDefault();
    for (let round = 0; round < MAX_ROUNDS && pending.length > 0; round++) {
      const results = await Promise.allSettled(
        pending.map(guard => guard.settle()),
      );
      if (!results.every(r => r.status === "fulfilled" && r.value)) return;
      pending = [...guards].filter(guard => guard.needsWork());
    }
    if (pending.length === 0) await target.destroy();
  }

  function install() {
    if (removeNative || installing) return;
    installing = target
      .onCloseRequested(handle)
      .then(stop => {
        if (guards.size === 0) stop();
        else removeNative = stop;
      })
      .catch(report)
      .finally(() => {
        installing = null;
      });
  }

  function register(guard: CloseGuard) {
    guards.add(guard);
    install();
    return function unregister() {
      guards.delete(guard);
      if (guards.size === 0 && removeNative) {
        removeNative();
        removeNative = null;
      }
    };
  }

  return { register };
}
