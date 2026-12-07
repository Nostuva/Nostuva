import type { Box, Point } from "./shapeEditing";

export const LOUPE_SIZE = { width: 132, height: 88 };
export const LOUPE_ZOOM = 1.6;
const GAP = 28;
const MARGIN = 8;

function clamp(value: number, low: number, high: number) {
  return Math.min(Math.max(value, low), Math.max(low, high));
}

export function placeLoupe(finger: Point, area: Box, size = LOUPE_SIZE) {
  const minLeft = area.left + MARGIN;
  const maxLeft = area.left + area.width - MARGIN - size.width;
  const minTop = area.top + MARGIN;
  const maxTop = area.top + area.height - MARGIN - size.height;
  const above = finger.y - GAP - size.height;
  if (above >= minTop)
    return {
      side: "above" as const,
      left: clamp(finger.x - size.width / 2, minLeft, maxLeft),
      top: Math.min(above, maxTop),
    };
  const right = finger.x < area.left + area.width / 2;
  return {
    side: right ? ("right" as const) : ("left" as const),
    left: clamp(
      right ? finger.x + GAP : finger.x - GAP - size.width,
      minLeft,
      maxLeft,
    ),
    top: clamp(finger.y - size.height / 2, minTop, maxTop),
  };
}
