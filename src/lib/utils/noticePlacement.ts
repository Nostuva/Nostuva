import type { Attachment } from "svelte/attachments";

interface Bounds {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

const keepouts = new Set<HTMLElement>();
const listeners = new Set<() => void>();

function changed() {
  for (const listener of listeners) listener();
}

export const noticeKeepout: Attachment<HTMLElement> = node => {
  keepouts.add(node);
  changed();
  return () => {
    keepouts.delete(node);
    changed();
  };
};

export function noticeLift(
  notice: Bounds,
  obstacles: Bounds[],
  viewportHeight = Infinity,
): number {
  const overlapping = obstacles.filter(
    obstacle => notice.left < obstacle.right && notice.right > obstacle.left,
  );
  const candidates = [
    0,
    ...overlapping.flatMap(obstacle => [
      notice.bottom - obstacle.top + 12,
      notice.top - obstacle.bottom - 12,
    ]),
  ];
  const available = candidates.filter(
    lift =>
      notice.top - lift >= 12 &&
      notice.bottom - lift <= viewportHeight - 12 &&
      overlapping.every(
        obstacle =>
          notice.bottom - lift <= obstacle.top - 12 ||
          notice.top - lift >= obstacle.bottom + 12,
      ),
  );
  available.sort(
    (a, b) => Number(a < 0) - Number(b < 0) || Math.abs(a) - Math.abs(b),
  );
  return available[0] ?? 0;
}

export const avoidNoticeOverlap: Attachment<HTMLElement> = stage => {
  let frame = 0;
  let lift = 0;
  const resize = new ResizeObserver(schedule);
  const attributes = new MutationObserver(schedule);

  function measure() {
    frame = 0;
    const notice = stage.firstElementChild as HTMLElement | null;
    if (!notice) return;
    const rect = stage.getBoundingClientRect();
    const natural = {
      top: rect.top + lift,
      bottom: rect.bottom + lift,
      left: rect.left + notice.offsetLeft,
      right: rect.left + notice.offsetLeft + notice.offsetWidth,
    };
    lift = noticeLift(
      natural,
      [...keepouts]
        .filter(
          node =>
            node.getClientRects().length > 0 &&
            getComputedStyle(node).visibility === "visible" &&
            !node.closest("[inert]"),
        )
        .map(node => node.getBoundingClientRect()),
      window.innerHeight,
    );
    stage.style.transform = `translateY(${-lift}px)`;
  }

  function schedule() {
    if (!frame) frame = requestAnimationFrame(measure);
  }

  function observe() {
    resize.disconnect();
    resize.observe(stage);
    for (const node of keepouts) resize.observe(node);
    schedule();
  }

  listeners.add(observe);
  attributes.observe(stage, {
    attributes: true,
    attributeFilter: ["data-anchor", "data-chip", "data-covered"],
  });
  window.addEventListener("resize", schedule);
  document.addEventListener("scroll", schedule, true);
  observe();
  return () => {
    cancelAnimationFrame(frame);
    resize.disconnect();
    attributes.disconnect();
    listeners.delete(observe);
    window.removeEventListener("resize", schedule);
    document.removeEventListener("scroll", schedule, true);
    stage.style.removeProperty("transform");
  };
};
