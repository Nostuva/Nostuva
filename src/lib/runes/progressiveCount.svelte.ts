import { flushSync, untrack } from "svelte";
import { flushMasonry } from "$lib/attachments";
import {
  FIRST_CHUNK,
  followTotal,
  nextChunkSize,
} from "$lib/utils/progressiveMount";

export interface ProgressiveCountOptions {
  total: () => number;
  first: () => number;
  key: () => string;
  paused?: () => boolean;
}

export function createProgressiveCount(options: ProgressiveCountOptions) {
  let count = $state(untrack(options.first));
  let seenKey = untrack(options.key);
  let seenTotal = untrack(options.total);
  let chunk = FIRST_CHUNK;
  let frame: number | null = null;

  function step() {
    frame = null;
    const total = options.total();
    if (count >= total) return;
    if (options.paused?.()) {
      frame = requestAnimationFrame(step);
      return;
    }
    const began = performance.now();
    count = Math.min(total, count + chunk);
    flushSync();
    const mountMs = performance.now() - began;
    flushMasonry();
    chunk = nextChunkSize(count, chunk, mountMs);
    frame = requestAnimationFrame(step);
  }

  $effect(() => {
    const total = options.total();
    const key = options.key();
    const floor = options.first();
    untrack(() => {
      if (key !== seenKey) {
        seenKey = key;
        count = floor;
        chunk = FIRST_CHUNK;
      } else if (count >= seenTotal) {
        count = followTotal(count, seenTotal, total, floor);
      } else if (count < floor) {
        count = floor;
      }
      seenTotal = total;
      if (count < total && frame === null) frame = requestAnimationFrame(step);
    });
  });

  $effect(() => () => {
    if (frame !== null) cancelAnimationFrame(frame);
    frame = null;
  });

  return {
    get count() {
      return count;
    },
  };
}
