import { emitterFromPixels } from "./edgeColors";

export type FrameReply =
  | { ok: true; ring: Float32Array; bounds: object; cornerRadius: number }
  | { ok: false; tainted: boolean };

let scratch: OffscreenCanvas | null = null;

self.onmessage = (event: MessageEvent<{ bitmap: ImageBitmap }>) => {
  const { bitmap } = event.data;
  const { width, height } = bitmap;
  try {
    scratch ??= new OffscreenCanvas(width, height);
    if (scratch.width !== width) scratch.width = width;
    if (scratch.height !== height) scratch.height = height;
    const ctx = scratch.getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("no 2d context");
    ctx.drawImage(bitmap, 0, 0);
    const { data } = ctx.getImageData(0, 0, width, height);
    const emitter = emitterFromPixels(data, width, height);
    self.postMessage({ ok: true, ...emitter } satisfies FrameReply);
  } catch (error) {
    const tainted =
      error instanceof DOMException && error.name === "SecurityError";
    self.postMessage({ ok: false, tainted } satisfies FrameReply);
  } finally {
    bitmap.close();
  }
};
