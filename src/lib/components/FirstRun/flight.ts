import type { Rect } from "$lib/components/Field/types";

export interface Flight {
  dx: number;
  dy: number;
  scale: number;
}

const FLIGHT_MS = 640;
const FLIGHT_EASE = "cubic-bezier(0.16, 1, 0.3, 1)";
const MIN_SCALE = 0.12;

export function flightBetween(source: Rect, target: Rect): Flight {
  const fit = Math.min(source.w / target.w, source.h / target.h);
  return {
    dx: source.x + source.w / 2 - (target.x + target.w / 2),
    dy: source.y + source.h / 2 - (target.y + target.h / 2),
    scale: Math.min(1, Math.max(MIN_SCALE, fit)),
  };
}

export function rectOf(element: Element): Rect {
  const box = element.getBoundingClientRect();
  return { x: box.left, y: box.top, w: box.width, h: box.height };
}

export function flyFrom(element: HTMLElement, source: Rect): Animation | null {
  const target = rectOf(element);
  if (target.w < 1 || target.h < 1) return null;
  const { dx, dy, scale } = flightBetween(source, target);
  return element.animate(
    [
      { transform: `translate(${dx}px, ${dy}px) scale(${scale})` },
      { transform: "none" },
    ],
    { duration: FLIGHT_MS, easing: FLIGHT_EASE, fill: "backwards" },
  );
}
