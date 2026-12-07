import type { Rect } from "$lib/components/Field/types";

let remembered: Rect | null = null;

export function rememberStageRect(rect: Rect | null) {
  remembered = rect;
}

export function takeStageRect(): Rect | null {
  const rect = remembered;
  remembered = null;
  return rect;
}
