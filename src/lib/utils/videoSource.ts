import { type } from "@tauri-apps/plugin-os";
import { localMediaBaseUrl } from "../commands/localMedia";

const ATTACHMENT_PREFIX = "attachment://";
const ANDROID_ATTACHMENT_PREFIX = "http://attachment.localhost/";

let baseUrl: Promise<string> | undefined;

function needsLoopback(source: string): boolean {
  const platform = type();
  return (
    (platform === "linux" && source.startsWith(ATTACHMENT_PREFIX)) ||
    (platform === "android" &&
      (source.startsWith(ATTACHMENT_PREFIX) ||
        source.startsWith(ANDROID_ATTACHMENT_PREFIX)))
  );
}

function attachmentPath(source: string): string {
  return source.startsWith(ANDROID_ATTACHMENT_PREFIX)
    ? source.slice(ANDROID_ATTACHMENT_PREFIX.length)
    : source.slice(ATTACHMENT_PREFIX.length).replace(/^localhost\//, "");
}

function loopbackBase(): Promise<string> {
  baseUrl ??= localMediaBaseUrl().catch(error => {
    baseUrl = undefined;
    throw error;
  });
  return baseUrl;
}

export async function loadVideoSource(source: string, signal?: AbortSignal) {
  if (!needsLoopback(source)) return { src: source, release() {} };
  const base = await loopbackBase();
  if (signal?.aborted)
    throw new DOMException("Video load cancelled", "AbortError");
  return {
    src: `${base}/${attachmentPath(source)}`,
    release() {},
  };
}

export function bindVideoSource(
  video: HTMLVideoElement,
  source: string,
  onError: (error: unknown) => void,
  onReady?: () => void,
): () => void {
  const controller = new AbortController();
  function apply(src: string) {
    video.src = src;
    onReady?.();
  }
  if (!needsLoopback(source)) apply(source);
  else {
    loadVideoSource(source, controller.signal)
      .then(loaded => {
        if (!controller.signal.aborted) apply(loaded.src);
      })
      .catch(error => {
        if (!controller.signal.aborted) onError(error);
      });
  }
  return () => {
    controller.abort();
    video.pause();
    video.removeAttribute("src");
    video.load();
  };
}

type PlaybackClock = {
  now(): number;
  schedule(callback: () => void, delay: number): number;
  cancel(id: number): void;
};

const playbackClock: PlaybackClock = {
  now: () => performance.now(),
  schedule: (callback, delay) => window.setTimeout(callback, delay),
  cancel: id => window.clearTimeout(id),
};

export function watchVideoProgress(
  video: HTMLVideoElement,
  onError: (error: unknown) => void,
  clock: PlaybackClock,
) {
  let timer: number | undefined;
  let disposed = false;
  let attempts = 0;
  let retrying = false;
  let started = false;
  let lastProgress = clock.now();
  let lastTime = video.currentTime;
  let lastFrames = 0;
  let source = "";
  const document = video.ownerDocument;
  function cancel() {
    if (timer !== undefined) clock.cancel(timer);
    timer = undefined;
  }
  function schedule() {
    if (
      !disposed &&
      attempts < 2 &&
      timer === undefined &&
      !video.paused &&
      !video.ended
    )
      timer = clock.schedule(check, 50);
  }
  function reset() {
    lastProgress = clock.now();
    lastTime = video.currentTime;
    lastFrames = video.getVideoPlaybackQuality().totalVideoFrames;
    source = video.currentSrc || video.src;
  }
  function check() {
    timer = undefined;
    if (
      disposed ||
      video.paused ||
      video.ended ||
      !video.isConnected ||
      video.error ||
      source !== (video.currentSrc || video.src)
    )
      return;
    if (!started || video.seeking || document.visibilityState === "hidden") {
      reset();
      schedule();
      return;
    }
    const frames = video.getVideoPlaybackQuality().totalVideoFrames;
    if (frames !== lastFrames || Math.abs(video.currentTime - lastTime) > 0.05)
      reset();
    const bufferedAhead = Array.from(
      { length: video.buffered.length },
      (_, i) =>
        video.buffered.start(i) <= video.currentTime &&
        video.buffered.end(i) >= video.currentTime + 0.5,
    ).some(Boolean);
    if (
      attempts < 2 &&
      clock.now() - lastProgress >= 200 &&
      video.readyState >= 2 &&
      bufferedAhead
    ) {
      attempts++;
      retrying = true;
      video.pause();
      try {
        void video.play().catch(error => {
          if (
            !disposed &&
            !video.paused &&
            source === (video.currentSrc || video.src)
          )
            onError(error);
        });
      } catch (error) {
        if (!disposed) onError(error);
      }
      retrying = false;
      reset();
      schedule();
      return;
    }
    schedule();
  }
  function play() {
    if (attempts === 0) {
      started = false;
      reset();
      schedule();
    }
  }
  function playing() {
    started = true;
    reset();
    schedule();
  }
  function pause() {
    if (!retrying && video.paused) {
      cancel();
      attempts = 0;
    }
  }
  function seeking() {
    cancel();
  }
  function seeked() {
    attempts = 0;
    reset();
    schedule();
  }
  function visibility() {
    cancel();
    if (document.visibilityState !== "hidden") {
      reset();
      schedule();
    }
  }
  const listeners = {
    play,
    playing,
    pause,
    seeking,
    seeked,
    ended: cancel,
    emptied: cancel,
    error: cancel,
  };
  for (const [name, listener] of Object.entries(listeners))
    video.addEventListener(name, listener);
  document.addEventListener("visibilitychange", visibility);
  return () => {
    disposed = true;
    cancel();
    for (const [name, listener] of Object.entries(listeners))
      video.removeEventListener(name, listener);
    document.removeEventListener("visibilitychange", visibility);
  };
}

export function bindDetailVideoSource(
  video: HTMLVideoElement,
  source: string,
  onError: (error: unknown) => void,
  clock = playbackClock,
): () => void {
  const releaseSource = bindVideoSource(video, source, onError);
  const releaseProgress =
    type() === "linux" && source.startsWith(ATTACHMENT_PREFIX)
      ? watchVideoProgress(video, onError, clock)
      : () => {};
  return () => {
    releaseProgress();
    releaseSource();
  };
}
