export function rememberedKeyboardHeight(px: number): number | null {
  return Number.isFinite(px) && px >= 120 && px <= 600 ? Math.round(px) : null;
}
