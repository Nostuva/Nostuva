export const FADE_LEFT_PX = 28;
export const FADE_RIGHT_PX = 36;
export const MIN_THUMB_PX = 28;

const EDGE_SLACK_PX = 2;

export interface ScrollMetrics {
  max: number;
  thumbWidth: number;
  thumbLeft: number;
}

export function scrollMetrics(
  clientWidth: number,
  scrollWidth: number,
  scrollLeft: number,
  trackWidth = clientWidth,
): ScrollMetrics | null {
  const max = scrollWidth - clientWidth;
  if (max <= EDGE_SLACK_PX) return null;
  const thumbWidth = Math.max(
    MIN_THUMB_PX,
    trackWidth * (clientWidth / scrollWidth),
  );
  return {
    max,
    thumbWidth,
    thumbLeft: (trackWidth - thumbWidth) * (scrollLeft / max),
  };
}

export function fadesFor(
  scrollLeft: number,
  max: number,
  pinned: boolean,
): { left: number; right: number } {
  return {
    left: !pinned && scrollLeft > EDGE_SLACK_PX ? FADE_LEFT_PX : 0,
    right: max - scrollLeft > EDGE_SLACK_PX ? FADE_RIGHT_PX : 0,
  };
}

export function scrollForPointer(
  metrics: ScrollMetrics,
  trackWidth: number,
  pointerX: number,
  grabOffset: number,
): number {
  const span = trackWidth - metrics.thumbWidth;
  if (span <= 0) return 0;
  const ratio = (pointerX - grabOffset) / span;
  return Math.max(0, Math.min(1, ratio)) * metrics.max;
}
