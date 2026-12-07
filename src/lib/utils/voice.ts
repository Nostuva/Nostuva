import type { VoiceMeta } from "$lib/types/voice";

export const DISCARD_CONFIRM_THRESHOLD_MS = 10_000;

export function formatDuration(durationMs: number): string {
  const totalSeconds = Math.max(0, Math.floor(durationMs / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const pad = (value: number) => String(value).padStart(2, "0");
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(seconds)}`
    : `${minutes}:${pad(seconds)}`;
}

export function needsDiscardConfirmation(elapsedMs: number): boolean {
  return elapsedMs >= DISCARD_CONFIRM_THRESHOLD_MS;
}

export function parseWaveform(raw: VoiceMeta["waveform"]): number[] {
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter(
          (value): value is number =>
            typeof value === "number" && Number.isFinite(value),
        )
      : [];
  } catch {
    return [];
  }
}

export function fallbackWaveform(bars: number): number[] {
  return Array.from({ length: bars }, (_, index) => 12 + (index % 3) * 4);
}

export function resampleWaveform(levels: number[], bars: number): number[] {
  if (levels.length === 0) return fallbackWaveform(bars);
  return Array.from({ length: bars }, (_, bar) => {
    const start = Math.floor((bar * levels.length) / bars);
    const end = Math.max(
      start + 1,
      Math.floor(((bar + 1) * levels.length) / bars),
    );
    const bucket = levels.slice(start, end);
    return Math.max(...bucket);
  });
}

export function pushLevel(
  levels: number[],
  peak: number,
  capacity: number,
): number[] {
  const next = levels.length >= capacity ? levels.slice(1) : levels.slice();
  next.push(Math.min(1, Math.max(0, peak)));
  return next;
}
