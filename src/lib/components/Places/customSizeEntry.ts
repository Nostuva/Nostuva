import { CUSTOM_SIZE_PX } from "../Note/extensions/textStyle/sizes";

export const CUSTOM_SIZE_PAUSE_MS = 400;

export function typedCustomSize(text: string): number | null {
  if (!text.trim()) return null;
  const typed = Number(text);
  return Number.isFinite(typed) ? typed : null;
}

export function sizeToApplyWhilePaused(text: string): number | null {
  const typed = typedCustomSize(text);
  if (typed === null) return null;
  const inRange = typed >= CUSTOM_SIZE_PX.min && typed <= CUSTOM_SIZE_PX.max;
  return inRange ? typed : null;
}
