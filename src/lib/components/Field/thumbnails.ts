import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { derivativeUrl, derivativesEnabled } from "$lib/utils/imageDerivative";
import { isFieldThumbnailBroken, markFieldThumbnailBroken } from "./broken";

export const FIELD_THUMBNAIL_WIDTH = 320;
const JPEG_QUALITY = 0.82;
const CONCURRENCY = 2;
const KEEP = 96;

const settled = new Map<string, string>();
const pending = new Map<string, Promise<string | null>>();
const waiting: (() => void)[] = [];
let running = 0;

function acquire(): Promise<void> {
  if (running < CONCURRENCY) {
    running++;
    return Promise.resolve();
  }
  return new Promise(resolve => waiting.push(resolve));
}

function release() {
  const next = waiting.shift();
  if (next) next();
  else running--;
}

async function shrink(blob: Blob, target: number): Promise<Blob> {
  const bitmap = await createImageBitmap(blob, {
    resizeWidth: target,
    resizeQuality: "medium",
  }).catch(() => createImageBitmap(blob));
  const width = Math.min(target, bitmap.width);
  const height = Math.max(
    1,
    Math.round((width * bitmap.height) / bitmap.width),
  );
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  canvas.getContext("2d")!.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  return new Promise((resolve, reject) =>
    canvas.toBlob(
      out => (out ? resolve(out) : reject(new Error("encode failed"))),
      "image/jpeg",
      JPEG_QUALITY,
    ),
  );
}

async function produce(
  attachmentId: string,
  width: number,
): Promise<string | null> {
  await acquire();
  try {
    // A stored copy at least `width` wide where there is one; Rust sends the original otherwise.
    const response = await fetch(
      derivativesEnabled()
        ? derivativeUrl(attachmentId, "cover", width, 0)
        : attachmentUrl(attachmentId),
    );
    if (!response.ok) return null;
    return URL.createObjectURL(await shrink(await response.blob(), width));
  } catch {
    return null;
  } finally {
    release();
  }
}

function keyOf(attachmentId: string, width: number) {
  return width === FIELD_THUMBNAIL_WIDTH
    ? attachmentId
    : `${attachmentId}@${width}`;
}

function remember(key: string, url: string) {
  settled.set(key, url);
  while (settled.size > KEEP) {
    const [oldest, stale] = settled.entries().next().value!;
    settled.delete(oldest);
    pending.delete(oldest);
    URL.revokeObjectURL(stale);
  }
}

export function peekFieldThumbnail(
  attachmentId: string,
  width = FIELD_THUMBNAIL_WIDTH,
): string | undefined {
  return settled.get(keyOf(attachmentId, width));
}

export function fieldThumbnail(
  attachmentId: string,
  width = FIELD_THUMBNAIL_WIDTH,
): Promise<string | null> {
  const key = keyOf(attachmentId, width);
  const known = settled.get(key);
  if (known) return Promise.resolve(known);
  if (isFieldThumbnailBroken(attachmentId)) return Promise.resolve(null);
  let job = pending.get(key);
  if (!job) {
    job = produce(attachmentId, width).then(url => {
      if (url) remember(key, url);
      else {
        pending.delete(key);
        markFieldThumbnailBroken(attachmentId);
      }
      return url;
    });
    pending.set(key, job);
  }
  return job;
}
