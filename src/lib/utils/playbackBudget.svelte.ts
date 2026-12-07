import { type } from "@tauri-apps/plugin-os";
import {
  createPlaybackPressure,
  createPlaybackQueue,
  isWindowActive,
  playbackCost,
  playbackLimit,
  playbackStruggling,
  type PlaybackMedia,
} from "./playbackQueue";

const mobile = ["android", "ios"].includes(type());
const memory = (navigator as Navigator & { deviceMemory?: number })
  .deviceMemory;
const pressure = createPlaybackPressure(
  playbackLimit(mobile, navigator.hardwareConcurrency, memory),
);
const queue = createPlaybackQueue(pressure.limit);
interface PlaybackSignal {
  struggling: boolean;
  frozen: boolean;
  recover(): void;
}

const monitors = new Set<
  (now: number, active: boolean) => PlaybackSignal | undefined
>();
const demand = new Set<symbol>();
let active = false;
let timer: ReturnType<typeof setInterval> | undefined;

function syncWindowActivity() {
  active = isWindowActive(
    document.visibilityState,
    document.hasFocus(),
    mobile,
  );
  queue.setActive(active);
  pressure.sample(performance.now(), false, false);
}

function sample() {
  const now = performance.now();
  const signals = [...monitors]
    .map(monitor => monitor(now, active))
    .filter((signal): signal is PlaybackSignal => signal !== undefined);
  const struggling =
    signals.some(signal => signal.struggling) ||
    (signals.length > 1 && signals.every(signal => signal.frozen));
  queue.setLimit(pressure.sample(now, struggling, active));
  if (!struggling)
    for (const signal of signals) if (signal.frozen) signal.recover();
}

function startSampling() {
  timer ??= setInterval(sample, 1000);
}

function stopSampling() {
  if (demand.size || timer === undefined) return;
  clearInterval(timer);
  timer = undefined;
}

document.addEventListener("visibilitychange", syncWindowActivity);
window.addEventListener("focus", syncWindowActivity);
window.addEventListener("blur", syncWindowActivity);
syncWindowActivity();

export function createPlaybackSlot() {
  const identity = Symbol();
  let granted = $state(false);
  let suspended = $state(false);
  let player: HTMLVideoElement | undefined;
  const ticket = queue.join({
    granted: () => {
      granted = true;
      suspended = false;
    },
    revoked: () => {
      player?.pause();
      granted = false;
      suspended = false;
    },
    suspended: () => {
      player?.pause();
      suspended = true;
    },
    resumed: () => (suspended = false),
  });

  function observe(
    video: HTMLVideoElement,
    media: () => PlaybackMedia,
    restart: () => void = ticket.fail,
  ) {
    player = video;
    let started = performance.now();
    let sampled = started;
    let previousTime = video.currentTime;
    let previousQuality = video.getVideoPlaybackQuality?.();
    let late = 0;
    let lastFrameAt = started;
    let observedFrames = 0;
    let callback: number | undefined;
    let disposed = false;
    let recoveries = 0;
    let latest: PlaybackSignal = {
      frozen: false,
      struggling: false,
      recover() {},
    };
    const frameCallbacks =
      typeof video.requestVideoFrameCallback === "function";

    function metadata() {
      const info = media();
      ticket.setCost(
        playbackCost({
          ...info,
          width: video.videoWidth || info.width,
          height: video.videoHeight || info.height,
          duration: video.duration,
        }),
      );
    }

    function frame(now: number, frame: VideoFrameCallbackMetadata) {
      if (disposed) return;
      const arrived = performance.now();
      if (
        granted &&
        !suspended &&
        ((observedFrames > 0 && arrived - lastFrameAt > 125) ||
          (frame.expectedDisplayTime > 0 &&
            now - frame.expectedDisplayTime > 50))
      )
        late++;
      observedFrames++;
      lastFrameAt = arrived;
      callback = video.requestVideoFrameCallback(frameCallback);
    }

    const frameCallback: VideoFrameRequestCallback = frame;
    if (frameCallbacks)
      callback = video.requestVideoFrameCallback(frameCallback);
    video.addEventListener("loadedmetadata", metadata);
    metadata();

    function monitor(now: number, windowActive: boolean) {
      const quality = video.getVideoPlaybackQuality?.();
      const currentTime = video.currentTime;
      const elapsed = now - sampled;
      if (!windowActive || !granted || suspended) {
        started = now;
        sampled = now;
        previousTime = currentTime;
        previousQuality = quality;
        late = 0;
        lastFrameAt = now;
        observedFrames = 0;
        latest = { frozen: false, struggling: false, recover() {} };
        return;
      }
      if (elapsed < 2000) return latest;
      let advanced = currentTime - previousTime;
      if (advanced < 0 && Number.isFinite(video.duration))
        advanced += video.duration;
      const total = Math.max(
        0,
        (quality?.totalVideoFrames ?? 0) -
          (previousQuality?.totalVideoFrames ?? 0),
      );
      const frozen = advanced < 0.05 && total === 0;
      if (!frozen) recoveries = 0;
      const signal = {
        frozen,
        struggling: playbackStruggling({
          total,
          dropped: Math.max(
            0,
            (quality?.droppedVideoFrames ?? 0) -
              (previousQuality?.droppedVideoFrames ?? 0),
          ),
          late: frozen ? 0 : late,
          elapsed,
          advanced: frozen ? elapsed / 1000 : advanced,
          observedFrames: frozen ? 0 : observedFrames,
          frameAge: now - lastFrameAt,
        }),
        recover() {
          if (disposed || !granted || suspended) return;
          if (recoveries >= 2) ticket.fail();
          else {
            recoveries++;
            started = now;
            lastFrameAt = now;
            observedFrames = 0;
            latest = { frozen: false, struggling: false, recover() {} };
            restart();
          }
        },
      };
      previousQuality = quality;
      previousTime = currentTime;
      sampled = now;
      late = 0;
      latest =
        now - started >= 4000
          ? signal
          : { frozen: false, struggling: false, recover() {} };
      return latest;
    }

    monitors.add(monitor);
    startSampling();
    return () => {
      disposed = true;
      if (callback !== undefined) video.cancelVideoFrameCallback(callback);
      video.removeEventListener("loadedmetadata", metadata);
      monitors.delete(monitor);
      if (player === video) player = undefined;
      stopSampling();
    };
  }

  return {
    get granted() {
      return granted;
    },
    get suspended() {
      return suspended;
    },
    want(wanting: boolean) {
      if (wanting) demand.add(identity);
      else demand.delete(identity);
      ticket.want(wanting);
      if (demand.size) startSampling();
      else stopSampling();
    },
    setCost: ticket.setCost,
    fail: ticket.fail,
    played: ticket.played,
    looped: ticket.looped,
    observe,
  };
}
