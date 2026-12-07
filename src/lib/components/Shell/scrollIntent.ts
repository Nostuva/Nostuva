export const CONDENSE_AFTER_PX = 16;
export const HIDE_AFTER_PX = 120;
export const DOWN_TRAVEL_PX = 28;
export const UP_TRAVEL_PX = 14;
export const END_ZONE_PX = 72;

export interface ScrollIntent {
  condensed: boolean;
  hidden: boolean;
  direction: number;
  travel: number;
}

export interface ScrollSample {
  y: number;
  delta: number;
  viewportHeight: number;
  documentHeight: number;
}

export function keyboardLift(
  layoutHeight: number,
  visualHeight: number,
  offsetTop: number,
): number {
  return Math.max(0, Math.round(layoutHeight - visualHeight - offsetTop));
}

export function nextScrollIntent(
  previous: ScrollIntent,
  sample: ScrollSample,
): ScrollIntent {
  const condensed = sample.y > CONDENSE_AFTER_PX;
  const nearEnd =
    sample.y + sample.viewportHeight >= sample.documentHeight - END_ZONE_PX;
  if (sample.y <= CONDENSE_AFTER_PX * 2 || nearEnd) {
    return { condensed, hidden: false, direction: 0, travel: 0 };
  }
  if (sample.delta === 0) return { ...previous, condensed };
  const sign = Math.sign(sample.delta);
  const sameWay = sign === previous.direction;
  const travel = (sameWay ? previous.travel : 0) + sample.delta;
  let hidden = previous.hidden;
  if (sign > 0 && travel > DOWN_TRAVEL_PX && sample.y > HIDE_AFTER_PX)
    hidden = true;
  if (sign < 0 && -travel > UP_TRAVEL_PX) hidden = false;
  return { condensed, hidden, direction: sign, travel };
}
