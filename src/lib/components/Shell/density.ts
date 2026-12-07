import type { MemoryLayout } from "$lib/utils/memoryLayout";

export const DENSITY_ORDER: readonly MemoryLayout[] = [
  "compact",
  "normal",
  "wide",
];

export const PINCH_STEP_RATIO = 1.22;

export function stepLayout(
  current: MemoryLayout,
  direction: 1 | -1,
): MemoryLayout {
  const at = DENSITY_ORDER.indexOf(current);
  const next = Math.min(DENSITY_ORDER.length - 1, Math.max(0, at + direction));
  return DENSITY_ORDER[next];
}

export function pinchDirection(ratio: number): 1 | -1 | 0 {
  if (ratio >= PINCH_STEP_RATIO) return 1;
  if (ratio <= 1 / PINCH_STEP_RATIO) return -1;
  return 0;
}
