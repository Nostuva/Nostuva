export interface PosterRequest {
  readonly posterId: Promise<string | null>;
  cancel(): void;
}

type Outcome =
  { kind: "made"; posterId: string } | { kind: "failed" } | { kind: "skipped" };

interface Entry {
  refs: number;
  posterId: Promise<string | null>;
}

export function createPosterQueue<Job>(
  keyOf: (job: Job) => string,
  generate: (job: Job) => Promise<string>,
) {
  const settled = new Map<string, string | null>();
  const pending = new Map<string, Entry>();
  let tail: Promise<unknown> = Promise.resolve();

  function schedule(job: Job, entry: Entry): Promise<string | null> {
    const turn = tail.then(async (): Promise<Outcome> => {
      if (entry.refs === 0) return { kind: "skipped" };
      try {
        return { kind: "made", posterId: await generate(job) };
      } catch {
        return { kind: "failed" };
      }
    });
    tail = turn;
    return turn.then(outcome => {
      const key = keyOf(job);
      pending.delete(key);
      const posterId = outcome.kind === "made" ? outcome.posterId : null;
      if (outcome.kind !== "skipped") settled.set(key, posterId);
      return posterId;
    });
  }

  function request(job: Job): PosterRequest {
    const key = keyOf(job);
    const known = settled.get(key);
    if (known !== undefined) {
      return { posterId: Promise.resolve(known), cancel() {} };
    }
    let entry = pending.get(key);
    if (!entry) {
      const created: Entry = { refs: 0, posterId: null! };
      created.posterId = schedule(job, created);
      pending.set(key, created);
      entry = created;
    }
    const joined = entry;
    joined.refs++;
    let cancelled = false;
    return {
      posterId: joined.posterId,
      cancel() {
        if (cancelled) return;
        cancelled = true;
        joined.refs--;
      },
    };
  }

  function forgetAll() {
    settled.clear();
  }

  return { request, forgetAll };
}
