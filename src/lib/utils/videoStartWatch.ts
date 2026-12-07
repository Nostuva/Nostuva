export const VIDEO_START_TIMEOUT_MS = 15_000;

const HAVE_METADATA = 1;

type Timers = {
  schedule(callback: () => void, delay: number): unknown;
  cancel(handle: unknown): void;
};

const browserTimers: Timers = {
  schedule: (callback, delay) => window.setTimeout(callback, delay),
  cancel: handle => window.clearTimeout(handle as number),
};

// A decoder that hangs raises no error event, so only elapsed time tells.
export function watchVideoStart(
  video: Pick<
    HTMLVideoElement,
    "readyState" | "addEventListener" | "removeEventListener"
  >,
  onStall: () => void,
  onStart: () => void,
  timeout = VIDEO_START_TIMEOUT_MS,
  timers: Timers = browserTimers,
): () => void {
  const handle = timers.schedule(() => {
    if (video.readyState < HAVE_METADATA) onStall();
  }, timeout);
  function started() {
    timers.cancel(handle);
    onStart();
  }
  video.addEventListener("loadedmetadata", started);
  return () => {
    timers.cancel(handle);
    video.removeEventListener("loadedmetadata", started);
  };
}
