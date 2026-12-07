// One requestAnimationFrame loop for the whole run. The rAF callback only timestamps
// the frame (gap sampling) and applies writes such as the scroll position; every DOM
// read (readiness waits, visible cards) runs in a task posted from it, which runs after
// that frame's rendering update, when layout is already clean. So the runner never
// forces an extra layout, and a readiness time is the start of the first frame whose
// rendering showed the condition.

type Check = (now: number) => boolean;

interface Waiter {
  check: Check;
  deadline: number;
  resolve: (at: number | null) => void;
}

const waiters = new Set<Waiter>();
const beforePaint = new Set<(now: number) => void>();
const afterPaint = new Set<(now: number) => void>();
const channel = new MessageChannel();
let recording: number[] | null = null;
let running = false;
let painted = 0;

function frame(now: number) {
  recording?.push(now);
  for (const task of beforePaint) task(now);
  painted = now;
  channel.port2.postMessage(null);
  requestAnimationFrame(frame);
}

function afterFrame() {
  const now = painted;
  for (const task of afterPaint) task(now);
  for (const waiter of waiters) {
    if (waiter.check(now)) {
      waiters.delete(waiter);
      waiter.resolve(now);
    } else if (now >= waiter.deadline) {
      waiters.delete(waiter);
      waiter.resolve(null);
    }
  }
}

export function startFrames() {
  if (running) return;
  running = true;
  channel.port1.onmessage = afterFrame;
  requestAnimationFrame(frame);
}

/** Resolves with the frame time at which `check` first held, or null on timeout. */
export function frameWhen(check: Check, timeoutMs: number) {
  return new Promise<number | null>(resolve => {
    waiters.add({ check, deadline: performance.now() + timeoutMs, resolve });
  });
}

export function nextFrame() {
  return frameWhen(() => true, 60_000);
}

/** Runs after each frame's rendering update; DOM reads here force no layout. */
export function everyFrame(task: (now: number) => void) {
  afterPaint.add(task);
  return () => afterPaint.delete(task);
}

/** Runs in the rAF callback; for writes only (no layout reads). */
export function beforeEachPaint(task: (now: number) => void) {
  beforePaint.add(task);
  return () => beforePaint.delete(task);
}

export function recordFrames() {
  const times: number[] = [];
  recording = times;
  return () => {
    if (recording === times) recording = null;
    return times;
  };
}

export function sleep(ms: number) {
  return new Promise<void>(resolve => setTimeout(resolve, ms));
}

export interface GapSummary {
  frames: number;
  durationMs: number;
  maxGapMs: number;
  p50GapMs: number;
  p95GapMs: number;
  p99GapMs: number;
  pausesOver50: number;
  pausesOver100: number;
  /** Gaps over 34 ms (two frames at 60 Hz), rounded, in order. */
  longGapsMs: number[];
}

function percentile(sorted: number[], p: number) {
  if (sorted.length === 0) return 0;
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))];
}

export function summarizeGaps(times: number[]): GapSummary {
  const gaps = times.slice(1).map((t, i) => t - times[i]);
  const sorted = [...gaps].sort((a, b) => a - b);
  const round = (n: number) => Math.round(n * 10) / 10;
  return {
    frames: times.length,
    durationMs: round((times.at(-1) ?? 0) - (times[0] ?? 0)),
    maxGapMs: round(sorted.at(-1) ?? 0),
    p50GapMs: round(percentile(sorted, 0.5)),
    p95GapMs: round(percentile(sorted, 0.95)),
    p99GapMs: round(percentile(sorted, 0.99)),
    pausesOver50: gaps.filter(gap => gap > 50).length,
    pausesOver100: gaps.filter(gap => gap > 100).length,
    longGapsMs: gaps.filter(gap => gap > 34).map(gap => Math.round(gap)),
  };
}
