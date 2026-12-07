export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export const SCREEN_MARGIN = 8;
const ANCHOR_GAP = 8;

function alongAxis(
  start: number,
  end: number,
  low: number,
  high: number,
  margin: number,
) {
  if (start < low + margin) return low + margin - start;
  if (end > high - margin)
    return Math.max(high - margin - end, low + margin - start);
  return 0;
}

export function fitInto(
  box: Box,
  bounds: Box,
  anchor: Box | null,
  margin = SCREEN_MARGIN,
) {
  const dx = alongAxis(box.left, box.right, bounds.left, bounds.right, margin);
  const height = box.bottom - box.top;
  const dy = alongAxis(box.top, box.bottom, bounds.top, bounds.bottom, margin);
  if (dy === 0 || !anchor) return { dx, dy };
  const flippedTop =
    dy < 0 ? anchor.top - ANCHOR_GAP - height : anchor.bottom + ANCHOR_GAP;
  const fits =
    flippedTop >= bounds.top + margin &&
    flippedTop + height <= bounds.bottom - margin;
  return { dx, dy: fits ? flippedTop - box.top : dy };
}
