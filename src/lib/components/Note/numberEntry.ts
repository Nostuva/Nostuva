export interface NumberLimits {
  min: number;
  max: number;
}

export function parseNumberDraft(text: string): number | null {
  const cleaned = text.trim().replace(",", ".");
  if (!/^\d*\.?\d+$|^\d+\.$/.test(cleaned)) return null;
  const value = Number(cleaned);
  return Number.isFinite(value) ? value : null;
}

export function clampNumber(value: number, { min, max }: NumberLimits): number {
  return Math.min(max, Math.max(min, value));
}

export function roundTo(value: number, decimals: number): number {
  const factor = 10 ** decimals;
  return Math.round(value * factor) / factor;
}

export function formatNumber(value: number, decimals: number): string {
  return roundTo(value, decimals).toFixed(decimals);
}

export function liveValue(
  text: string,
  limits: NumberLimits,
  decimals: number,
): number | null {
  const value = parseNumberDraft(text);
  if (value === null || value < limits.min || value > limits.max) return null;
  return roundTo(value, decimals);
}

export function committedValue(
  text: string,
  limits: NumberLimits,
  decimals: number,
): number | null {
  const value = parseNumberDraft(text);
  return value === null ? null : roundTo(clampNumber(value, limits), decimals);
}

export interface ScrubZone {
  label: string;
  perPixel: number;
}

const SWEEP_REACH_PX = 300;
const PIXELS_PER_STEP = 10;
export const ZONE_DISTANCES_PX = [40, 96] as const;
export const COARSE_FACTOR = 10;
export const FINE_FACTOR = 0.1;

export function smallestUnit(decimals: number): number {
  return 10 ** -decimals;
}

export function scrubZones(
  limits: NumberLimits,
  decimals: number,
  step: number,
): ScrubZone[] {
  const unit = smallestUnit(decimals);
  const sweep = (limits.max - limits.min) / SWEEP_REACH_PX;
  const zones: ScrubZone[] = [{ label: "Sweep", perPixel: sweep }];
  const stepZone = Math.max(step, unit);
  if (stepZone / PIXELS_PER_STEP < sweep) {
    zones.push({
      label: `Step ${formatNumber(stepZone, decimals)}`,
      perPixel: stepZone / PIXELS_PER_STEP,
    });
  }
  if (unit < stepZone) {
    zones.push({
      label: `Fine ${formatNumber(unit, decimals)}`,
      perPixel: unit / PIXELS_PER_STEP,
    });
  }
  return zones;
}

export function zoneIndexFor(distance: number, zoneCount: number): number {
  const crossed = ZONE_DISTANCES_PX.filter(edge => distance > edge).length;
  return Math.min(crossed, zoneCount - 1);
}

export function advanceScrub(
  exact: number,
  deltaPixels: number,
  perPixel: number,
  limits: NumberLimits,
): number {
  return clampNumber(exact + deltaPixels * perPixel, limits);
}

export function arrowStep(
  step: number,
  decimals: number,
  modifiers: { shift: boolean; alt: boolean },
): number {
  if (modifiers.shift) return step * COARSE_FACTOR;
  if (modifiers.alt) return smallestUnit(decimals);
  return step;
}

export function distanceFromBand(
  pointerY: number,
  band: { top: number; bottom: number },
): number {
  if (pointerY < band.top) return band.top - pointerY;
  if (pointerY > band.bottom) return pointerY - band.bottom;
  return 0;
}
