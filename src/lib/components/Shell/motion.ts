const STEPS = 16;

export function reducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export function motionMs(ms: number): number {
  return reducedMotion() ? 0 : ms;
}

function easeOut(t: number): number {
  return 1 - (1 - t) ** 3;
}

export function widen(
  box: HTMLElement,
  inner: HTMLElement,
  from: DOMRect,
  to: DOMRect,
  ms: number,
) {
  const duration = motionMs(ms);
  const scale = from.width / to.width;
  const shift = from.left - to.left;
  const unchanged = Math.abs(scale - 1) < 0.01 && Math.abs(shift) < 1;
  if (!duration || to.width === 0 || unchanged) return;
  const frames = Array.from({ length: STEPS + 1 }, (_, step) => {
    const progress = easeOut(step / STEPS);
    return {
      shift: shift * (1 - progress),
      scale: scale + (1 - scale) * progress,
    };
  });
  const options: KeyframeAnimationOptions = { duration, easing: "linear" };
  box.animate(
    frames.map(frame => ({
      transform: `translateX(${frame.shift}px) scaleX(${frame.scale})`,
    })),
    options,
  );
  inner.animate(
    frames.map(frame => ({ transform: `scaleX(${1 / frame.scale})` })),
    options,
  );
}

export function rise(_node: Element, { ms = 260 }: { ms?: number } = {}) {
  return {
    duration: motionMs(ms),
    css: (t: number) =>
      `transform: translateY(${(1 - easeOut(t)) * 100}%); opacity: ${Math.min(1, t * 3)}`,
  };
}

const FLIGHT_FROM_SCALE = 0.3;

function lotusCentre(): { x: number; y: number } | null {
  const anchor = document.querySelector("[data-lotus-anchor]");
  if (!anchor) return null;
  const box = anchor.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
}

export function noticeFlight(
  node: Element,
  { ms = 280 }: { ms?: number } = {},
) {
  const origin = lotusCentre();
  const box = node.getBoundingClientRect();
  const shiftX = origin ? origin.x - (box.left + box.width / 2) : 0;
  const shiftY = origin
    ? Math.min(origin.y, window.innerHeight) - (box.top + box.height / 2)
    : 16;
  return {
    duration: motionMs(ms),
    css: (t: number) => {
      const eased = easeOut(t);
      const scale = FLIGHT_FROM_SCALE + (1 - FLIGHT_FROM_SCALE) * eased;
      return `opacity: ${Math.min(1, t * 2.4)}; transform: translate(${shiftX * (1 - eased)}px, ${shiftY * (1 - eased)}px) scale(${scale})`;
    },
  };
}
