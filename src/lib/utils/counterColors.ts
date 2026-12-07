import type { CounterKind } from "$lib/types/counters";

export interface ColorPreset {
  id: string;
  label: string;
  hex: string;
}

export const COUNTER_COLOR_PRESETS: ColorPreset[] = [
  { id: "gold", label: "Gold", hex: "#F5C842" },
  { id: "amber", label: "Amber", hex: "#F59E0B" },
  { id: "orange", label: "Orange", hex: "#F97316" },
  { id: "rose", label: "Rose", hex: "#FB7185" },
  { id: "violet", label: "Violet", hex: "#8B5CF6" },
  { id: "cyan", label: "Cyan", hex: "#22D3EE" },
  { id: "emerald", label: "Emerald", hex: "#10B981" },
  { id: "white", label: "White", hex: "#E5E5E5" },
];

export const DEFAULT_TEXT_COLOR = "#F5C842";
export const DEFAULT_GLOW_COLOR = "#F59E0B";
export const AUTO_TEXT_COLOR = "#F4F1EA";

export function resolveTextColor(
  textColor: string | null | undefined,
  kind?: CounterKind,
): string {
  if (textColor) return textColor;
  return kind === "increase_auto" ? AUTO_TEXT_COLOR : DEFAULT_TEXT_COLOR;
}

export function resolveGlowColor(
  glowColor: string | null | undefined,
  _kind?: CounterKind,
): string {
  return glowColor ?? DEFAULT_GLOW_COLOR;
}
