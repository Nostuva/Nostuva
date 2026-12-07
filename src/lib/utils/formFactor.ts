export const COMPACT_BELOW_PX = 640;
export const COMPACT_HYSTERESIS_PX = 16;

export function nextCompact(previous: boolean, width: number): boolean {
  if (previous) return width < COMPACT_BELOW_PX + COMPACT_HYSTERESIS_PX;
  return width < COMPACT_BELOW_PX;
}

export const SHORT_BELOW_PX = 520;

export function isShortViewport(height: number): boolean {
  return height < SHORT_BELOW_PX;
}
