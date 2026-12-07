let pending: {
  memoryId: string;
  waiting: boolean;
  release: () => void;
  promise: Promise<void>;
  timer: ReturnType<typeof setTimeout>;
} | null = null;

export function arm(memoryId: string) {
  release();
  let resume: () => void = () => {};
  const promise = new Promise<void>(resolve => {
    resume = resolve;
  });
  pending = {
    memoryId,
    waiting: false,
    release: resume,
    promise,
    timer: setTimeout(release, 30_000),
  };
  (
    globalThis as typeof globalThis & {
      __nostuvaLinkReplyProbe?: typeof afterReply;
    }
  ).__nostuvaLinkReplyProbe = afterReply;
}

export async function afterReply(memoryId: string) {
  if (!pending || pending.memoryId !== memoryId) return;
  const current = pending;
  current.waiting = true;
  await current.promise;
  if (pending === current) pending = null;
}

export function isWaiting() {
  return pending?.waiting ?? false;
}

export function release() {
  if (pending) clearTimeout(pending.timer);
  pending?.release();
  pending = null;
  delete (
    globalThis as typeof globalThis & {
      __nostuvaLinkReplyProbe?: typeof afterReply;
    }
  ).__nostuvaLinkReplyProbe;
}
