import type { Emitter, EmitterBounds } from "./edgeColors";
import type { FrameReply } from "./videoFrameWorker";

const SAMPLE_SIZE = 64;

export class FrameTainted extends Error {}

export interface VideoFrameReader {
  read(video: HTMLVideoElement): Promise<Emitter | null>;
  dispose(): void;
}

export function createVideoFrameReader(): VideoFrameReader | null {
  let worker: Worker;
  try {
    worker = new Worker(new URL("./videoFrameWorker.ts", import.meta.url), {
      type: "module",
    });
  } catch {
    return null;
  }
  let settle: ((reply: FrameReply | Error) => void) | null = null;
  let failed = false;
  let disposed = false;
  worker.onmessage = event => settle?.(event.data);
  worker.onerror = event => {
    event.preventDefault();
    failed = true;
    settle?.(new Error("frame worker failed"));
  };
  return {
    async read(video) {
      if (failed || disposed) throw new Error("frame worker unavailable");
      const longest = Math.max(video.videoWidth, video.videoHeight);
      if (!longest || video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA)
        return null;
      const scale = SAMPLE_SIZE / longest;
      const bitmap = await createImageBitmap(video, {
        resizeWidth: Math.max(8, Math.round(video.videoWidth * scale)),
        resizeHeight: Math.max(8, Math.round(video.videoHeight * scale)),
        resizeQuality: "low",
      });
      if (disposed || failed) {
        bitmap.close();
        throw new Error("frame worker unavailable");
      }
      const reply = await new Promise<FrameReply | Error>(resolve => {
        settle = resolve;
        try {
          worker.postMessage({ bitmap }, [bitmap]);
        } catch {
          bitmap.close();
          resolve(new Error("frame worker unavailable"));
        }
      });
      settle = null;
      if (reply instanceof Error) throw reply;
      if (!reply.ok)
        throw reply.tainted
          ? new FrameTainted()
          : new Error("frame unreadable");
      return {
        ring: reply.ring,
        bounds: reply.bounds as EmitterBounds,
        cornerRadius: reply.cornerRadius,
      };
    },
    dispose() {
      disposed = true;
      settle?.(new Error("disposed"));
      worker.terminate();
    },
  };
}
