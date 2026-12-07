export interface Sample {
  t: number;
  ms: number;
}

const MAX_SAMPLES = 40000;

const frames: Sample[] = [];
const scripts: Record<string, Sample[]> = {};
const marks: { t: number; label: string }[] = [];

function push(list: Sample[], sample: Sample) {
  list.push(sample);
  if (list.length > MAX_SAMPLES) list.shift();
}

export function recordFrameGap(t: number, ms: number) {
  push(frames, { t, ms });
}

export function recordScript(label: string, ms: number) {
  push((scripts[label] ??= []), { t: performance.now(), ms });
}

export function mark(label: string) {
  marks.push({ t: performance.now(), label });
}

export function percentile(values: number[], fraction: number) {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[
    Math.min(sorted.length - 1, Math.floor(sorted.length * fraction))
  ];
}

export function summarise(values: number[]) {
  return {
    count: values.length,
    median: percentile(values, 0.5),
    p95: percentile(values, 0.95),
    max: values.length ? Math.max(...values) : 0,
  };
}

export function scriptSummary(label: string, since = 0) {
  return summarise(
    (scripts[label] ?? []).filter(s => s.t >= since).map(s => s.ms),
  );
}

export function installMeter() {
  const api = {
    frames,
    scripts,
    marks,
    mark,
    now: () => performance.now(),
    reset() {
      frames.length = 0;
      marks.length = 0;
      for (const key of Object.keys(scripts)) delete scripts[key];
    },
    script: scriptSummary,
    window(from: number, to: number) {
      const inside = frames.filter(s => s.t >= from && s.t <= to);
      return {
        ...summarise(inside.map(s => s.ms)),
        longest: Math.max(0, ...inside.map(s => s.ms)),
      };
    },
  };
  (window as unknown as { __fieldMeter: typeof api }).__fieldMeter = api;
  return api;
}
