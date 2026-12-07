export interface SizeStep {
  id: string;
  label: string;
  value: string | null;
}

export const SIZE_STEPS: readonly SizeStep[] = [
  { id: "xs", label: "XS", value: "0.75em" },
  { id: "s", label: "S", value: "0.875em" },
  { id: "base", label: "Base", value: null },
  { id: "m", label: "M", value: "1.125em" },
  { id: "l", label: "L", value: "1.375em" },
  { id: "xl", label: "XL", value: "1.75em" },
  { id: "display", label: "Display", value: "2.25em" },
];

export const CUSTOM_SIZE_PX = { min: 8, max: 96 } as const;

export const REFERENCE_SIZE_PX = 16;

export function clampCustomSize(px: number): number {
  const rounded = Math.round(px * 2) / 2;
  return Math.min(CUSTOM_SIZE_PX.max, Math.max(CUSTOM_SIZE_PX.min, rounded));
}

export function customSizeValue(px: number): string | null {
  if (!Number.isFinite(px)) return null;
  return `${clampCustomSize(px)}px`;
}

export function sizeStepFor(value: string | null | undefined): SizeStep {
  const match = SIZE_STEPS.find(step => step.value === (value || null));
  return match ?? SIZE_STEPS.find(step => step.value === null)!;
}

export function isCustomSize(value: string | null | undefined): boolean {
  return Boolean(value) && !SIZE_STEPS.some(step => step.value === value);
}

export function sizePx(value: string, basePx: number): number | null {
  const match = /^(\d*\.?\d+)(em|rem|px)$/.exec(value.trim());
  if (!match) return null;
  const amount = Number(match[1]);
  return match[2] === "px" ? amount : amount * basePx;
}

export function sizeRatio(value: string): number | null {
  const match = /^(\d*\.?\d+)(em|rem|px)$/.exec(value.trim());
  if (!match) return null;
  const amount = Number(match[1]);
  return match[2] === "px" ? amount / REFERENCE_SIZE_PX : amount;
}

const CARD_RAMP = { follow: 0.4, floor: 0.85, ceiling: 1.3 } as const;

export function cardSizeValue(value: string): string | null {
  const ratio = sizeRatio(value);
  if (ratio === null) return null;
  const scaled = 1 + (ratio - 1) * CARD_RAMP.follow;
  const bounded = Math.min(
    CARD_RAMP.ceiling,
    Math.max(CARD_RAMP.floor, scaled),
  );
  return `${Math.round(bounded * 1000) / 1000}em`;
}
