import { canvasToJpegBase64 } from "./canvasJpeg";
import { classifyVideoError } from "./videoFailure";
import { loadVideoSource } from "./videoSource";

const MAX_DIMENSION = 960;
const CANDIDATE_SECONDS = [0.1, 0.5, 1.2, 2.2, 3.5, 5, 7];
const SAMPLE_SIDE = 16;
const DARK_LUMA = 14;
const EVENT_TIMEOUT_MS = 15_000;

function once(
  video: HTMLVideoElement,
  type: "loadeddata" | "seeked",
): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => finish(new Error(`Video ${type} timed out`)),
      EVENT_TIMEOUT_MS,
    );
    const finish = (error?: Error) => {
      clearTimeout(timer);
      video.removeEventListener(type, onType);
      video.removeEventListener("error", onError);
      if (error) reject(error);
      else resolve();
    };
    const onType = () => finish();
    const onError = () => void classifyVideoError(video).then(finish);
    video.addEventListener(type, onType);
    video.addEventListener("error", onError);
  });
}

function candidateSeconds(duration: number): number[] {
  const inside = CANDIDATE_SECONDS.filter(second => second < duration);
  return inside.length > 0 ? inside : [0];
}

function drawFrame(video: HTMLVideoElement): HTMLCanvasElement {
  const scale = Math.min(
    1,
    MAX_DIMENSION / Math.max(video.videoWidth, video.videoHeight),
  );
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
  canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
  canvas.getContext("2d")!.drawImage(video, 0, 0, canvas.width, canvas.height);
  return canvas;
}

function meanLuma(canvas: HTMLCanvasElement): number {
  const sample = document.createElement("canvas");
  sample.width = SAMPLE_SIDE;
  sample.height = SAMPLE_SIDE;
  const context = sample.getContext("2d", { willReadFrequently: true })!;
  context.drawImage(canvas, 0, 0, SAMPLE_SIDE, SAMPLE_SIDE);
  const { data } = context.getImageData(0, 0, SAMPLE_SIDE, SAMPLE_SIDE);
  let total = 0;
  for (let i = 0; i < data.length; i += 4) {
    total += 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2];
  }
  return total / (SAMPLE_SIDE * SAMPLE_SIDE);
}

async function withLoadedVideo<Source, T>(
  source: Source,
  load: (source: Source) => Promise<{ src: string; release: () => void }>,
  use: (video: HTMLVideoElement) => Promise<T>,
): Promise<T> {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.preload = "auto";
  video.crossOrigin = "anonymous";
  const loadedSource = await load(source);
  try {
    const loaded = once(video, "loadeddata");
    video.src = loadedSource.src;
    video.load();
    await loaded;
    return await use(video);
  } finally {
    video.removeAttribute("src");
    video.load();
    loadedSource.release();
  }
}

async function seek(video: HTMLVideoElement, second: number) {
  if (second <= 0) return;
  const seeked = once(video, "seeked");
  video.currentTime = second;
  await seeked;
}

export function captureVideoPoster<Source>(
  source: Source,
  load: (
    source: Source,
  ) => Promise<{ src: string; release: () => void }> = loadVideoSource as never,
): Promise<string> {
  return withLoadedVideo(source, load, async video => {
    let best: { canvas: HTMLCanvasElement; luma: number } | undefined;
    for (const second of candidateSeconds(video.duration)) {
      await seek(video, second);
      const canvas = drawFrame(video);
      const luma = meanLuma(canvas);
      if (!best || luma > best.luma) best = { canvas, luma };
      if (luma >= DARK_LUMA) break;
    }
    return canvasToJpegBase64(best!.canvas);
  });
}

/** JPEG stills spread evenly through the video, for cloud AI (which never gets the video itself). */
export function captureVideoFrames<Source>(
  source: Source,
  count: number,
  load: (
    source: Source,
  ) => Promise<{ src: string; release: () => void }> = loadVideoSource as never,
): Promise<string[]> {
  return withLoadedVideo(source, load, async video => {
    if (!video.videoWidth || !video.videoHeight)
      throw new Error("The video has no picture to take frames from");
    const duration = Number.isFinite(video.duration) ? video.duration : 0;
    const frames: string[] = [];
    // An unknown or zero length gives one frame, not six copies of the first.
    const taken = duration > 0 ? count : 1;
    for (let index = 0; index < taken; index++) {
      await seek(video, (duration * (index + 0.5)) / taken);
      frames.push(canvasToJpegBase64(drawFrame(video)));
    }
    return frames;
  });
}
