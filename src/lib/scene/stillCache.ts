import { untrack } from "svelte";
import { SvelteMap } from "svelte/reactivity";

const KEPT = 2;
const kept = new Map<
  string,
  { image: HTMLImageElement; ready: Promise<void> }
>();
const decoded = new Set<string>();

export function keepStill(url: string): Promise<void> {
  const known = kept.get(url);
  if (known) {
    kept.delete(url);
    kept.set(url, known);
    return known.ready;
  }
  const image = new Image();
  image.src = url;
  const ready = image
    .decode()
    .then(() => {
      if (kept.has(url)) decoded.add(url);
    })
    .catch(() => {});
  kept.set(url, { image, ready });
  while (kept.size > KEPT) {
    const oldest = kept.keys().next().value!;
    kept.delete(oldest);
    decoded.delete(oldest);
  }
  return ready;
}

export function stillDecoding(url: string | null): "sync" | "async" {
  return url && decoded.has(url) ? "sync" : "async";
}

export interface PaintedSize {
  w: number;
  h: number;
}

interface KeptPicture {
  image: HTMLImageElement;
  ready: Promise<void>;
  decoded: boolean;
  failed: boolean;
  claimed: boolean;
  generation: number;
  epoch: number;
}

export interface KeptPictureLimits {
  kept: number;
  speculative: number;
  missingKept: number;
  missingForMs: number;
}

export function keptPictures(limits: KeptPictureLimits) {
  const kept = new Map<string, KeptPicture>();
  const latest = new Map<string, number>();
  const missing = new SvelteMap<string, number>();
  let generations = 0;
  let epoch = 0;

  function isMissing(url: string) {
    const at = missing.get(url);
    return at !== undefined && Date.now() - at < limits.missingForMs;
  }

  function markMissing(url: string) {
    missing.delete(url);
    missing.set(url, Date.now());
    while (missing.size > limits.missingKept)
      missing.delete(missing.keys().next().value!);
  }

  function settle(url: string, picture: KeptPicture) {
    const current = latest.get(url) === picture.generation;
    if (current) latest.delete(url);
    return current;
  }

  function settled(picture: KeptPicture) {
    return picture.decoded || picture.failed;
  }

  function evict() {
    for (const [url, picture] of kept) {
      if (kept.size <= limits.kept) return;
      if (settled(picture) || !picture.claimed) drop(url, picture);
    }
  }

  function speculativePending() {
    let pending = 0;
    for (const picture of kept.values())
      if (!picture.claimed && !settled(picture)) pending++;
    return pending;
  }

  function drop(url: string, picture: KeptPicture) {
    if (kept.get(url) !== picture) return;
    kept.delete(url);
    if (!picture.decoded && !picture.failed) {
      latest.delete(url);
      picture.image.src = "";
    }
  }

  function entry(url: string, claimed: boolean) {
    const known = kept.get(url);
    if (known) {
      kept.delete(url);
      kept.set(url, known);
      known.claimed ||= claimed;
      return known;
    }
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.src = url;
    const picture: KeptPicture = {
      image,
      ready: Promise.resolve(),
      decoded: false,
      failed: false,
      claimed,
      generation: ++generations,
      epoch,
    };
    latest.set(url, picture.generation);
    picture.ready = image.decode().then(
      () => {
        picture.decoded = true;
        if (settle(url, picture)) missing.delete(url);
        evict();
      },
      () => {
        picture.failed = true;
        if (kept.get(url) === picture) kept.delete(url);
        if (settle(url, picture) && picture.epoch === epoch) markMissing(url);
        evict();
      },
    );
    kept.set(url, picture);
    evict();
    return picture;
  }

  function keep(url: string, speculative = false): Promise<void> {
    if (isMissing(url)) return Promise.resolve();
    if (!speculative) return entry(url, true).ready;
    const known = kept.get(url);
    if (known) return known.ready;
    if (speculativePending() >= limits.speculative) return Promise.resolve();
    return entry(url, false).ready;
  }

  function warm(url: string): () => void {
    if (isMissing(url) || kept.has(url)) return () => {};
    if (speculativePending() >= limits.speculative) return () => {};
    const picture = entry(url, false);
    return () => {
      if (!picture.claimed) drop(url, picture);
    };
  }

  function forget(url: string) {
    epoch++;
    missing.delete(url);
  }

  function paint(
    url: string,
    onPainted: (size: PaintedSize, node: HTMLCanvasElement) => void = () => {},
    onFailed: () => void = () => {},
  ) {
    return (node: HTMLCanvasElement) => {
      let live = true;
      if (untrack(() => isMissing(url))) {
        untrack(onFailed);
        return;
      }
      const attempt = (picture: KeptPicture, retry: boolean) => {
        const draw = () => {
          if (!live) return;
          if (!picture.decoded) {
            if (!picture.failed) return;
            // The picture was published while this lookup was in flight, so look again.
            if (retry && picture.epoch !== epoch)
              attempt(entry(url, true), false);
            else onFailed();
            return;
          }
          node.width = picture.image.naturalWidth;
          node.height = picture.image.naturalHeight;
          node.getContext("2d")?.drawImage(picture.image, 0, 0);
          onPainted({ w: node.width, h: node.height }, node);
        };
        if (picture.decoded) untrack(draw);
        else void picture.ready.then(draw);
      };
      attempt(entry(url, true), true);
      return () => {
        live = false;
      };
    };
  }

  return {
    keep,
    warm,
    forget,
    paint,
    missing: isMissing,
    size: () => kept.size,
  };
}

const smallStills = keptPictures({
  kept: Infinity,
  speculative: 0,
  missingKept: 8,
  missingForMs: 30_000,
});
const thumbnails = keptPictures({
  kept: 6,
  speculative: 2,
  missingKept: 64,
  missingForMs: 30_000,
});

export const keepSmallStill = smallStills.keep;
export const paintSmallStill = smallStills.paint;
export const keepThumbnail = thumbnails.keep;
export const warmThumbnail = thumbnails.warm;
export const forgetMissingThumbnail = thumbnails.forget;
export const paintThumbnail = thumbnails.paint;
export const thumbnailMissing = thumbnails.missing;
