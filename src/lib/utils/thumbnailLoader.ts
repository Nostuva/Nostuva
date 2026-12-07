export type ThumbnailKind = "video" | "pdf";

export interface ThumbnailJob {
  readonly url: Promise<string | null>;
  cancel(): void;
}

interface ThumbnailLoaderDeps {
  exists(id: string): Promise<boolean>;
  generate(id: string, kind: ThumbnailKind, width: number): Promise<void>;
  urlFor(id: string, version: number): string;
  failures?: {
    gaveUp(key: string): boolean;
    record(key: string, error: unknown): void;
    forget(key: string): void;
  };
  concurrency?: number;
}

interface Entry {
  refs: number;
  started: boolean;
  url: Promise<string | null>;
}

function failureKey(id: string, kind: ThumbnailKind): string {
  return `${kind}:${id}`;
}

export function createThumbnailLoader(deps: ThumbnailLoaderDeps) {
  const limit = deps.concurrency ?? 1;
  const resolved = new Map<string, string | null>();
  const pending = new Map<string, Entry>();
  const waiting: (() => void)[] = [];
  let running = 0;

  function acquireSlot(): Promise<void> {
    if (running < limit) {
      running++;
      return Promise.resolve();
    }
    return new Promise(resolve => waiting.push(resolve));
  }

  function releaseSlot() {
    const next = waiting.shift();
    if (next) next();
    else running--;
  }

  async function produce(
    id: string,
    kind: ThumbnailKind,
    width: () => number,
    entry: Entry,
  ): Promise<string | null> {
    try {
      if (await deps.exists(id)) return deps.urlFor(id, 0);
      const key = failureKey(id, kind);
      if (deps.failures?.gaveUp(key)) return null;
      await acquireSlot();
      try {
        if (entry.refs === 0) return null;
        entry.started = true;
        await deps.generate(id, kind, width());
      } catch (error) {
        deps.failures?.record(key, error);
        throw error;
      } finally {
        releaseSlot();
      }
      deps.failures?.forget(key);
      return deps.urlFor(id, Date.now());
    } catch {
      return null;
    }
  }

  function request(
    id: string,
    kind: ThumbnailKind,
    width: () => number,
  ): ThumbnailJob {
    const known = resolved.get(id);
    if (known !== undefined) {
      return { url: Promise.resolve(known), cancel() {} };
    }
    let entry = pending.get(id);
    if (!entry) {
      const created: Entry = { refs: 0, started: false, url: null! };
      created.url = produce(id, kind, width, created).then(url => {
        pending.delete(id);
        if (url !== null || created.started) resolved.set(id, url);
        return url;
      });
      pending.set(id, created);
      entry = created;
    }
    const joined = entry;
    joined.refs++;
    let cancelled = false;
    return {
      url: joined.url,
      cancel() {
        if (cancelled) return;
        cancelled = true;
        joined.refs--;
      },
    };
  }

  function forget(id: string) {
    resolved.delete(id);
  }

  return { request, forget };
}
