import { createDragVelocity } from "./dragGesture";
import { isTextEntry } from "./focus";
import type { Direction, Neighbours } from "./memoryNeighbours";
import {
  classifyAxis,
  commitsPage,
  directionOfSwipe,
  pageOffset,
  startsNearScreenEdge,
} from "./pagerGesture";

export interface PagerHost {
  neighbours(): Neighbours | null;
  blocked(): boolean;
  mountPreview(direction: Direction, into: HTMLElement): () => void;
  commit(direction: Direction): Promise<unknown>;
}

const GESTURE_OWNERS = [
  '[role="slider"]',
  '[role="application"]',
  "[data-owns-swipe]",
  "video",
  "audio",
  "canvas",
  'input[type="range"]',
].join(",");

const TEXT_FIELD =
  '[contenteditable]:not([contenteditable="false"]), input, textarea';
const PANS_WHEN_ZOOMED = "[data-pans-when-zoomed]";

export const ROUTE_SETTLED = "app:route-settled";

const COMMIT_MS = 240;
const SPRING_MS = 300;
const HANDOFF_FADE_MS = 160;
const EASING = "cubic-bezier(0.2, 0.8, 0.2, 1)";

function scrollsHorizontally(element: HTMLElement) {
  if (element.scrollWidth <= element.clientWidth + 1) return false;
  return /(auto|scroll)/.test(getComputedStyle(element).overflowX);
}

function editsTextField(target: Element) {
  if (!(target instanceof HTMLElement)) return false;
  const field = target.closest<HTMLElement>(TEXT_FIELD);
  const focused = document.activeElement;
  return (
    isTextEntry(field) &&
    focused instanceof HTMLElement &&
    (focused === field || field.contains(focused))
  );
}

export function ownsHorizontalGesture(
  target: EventTarget | null,
  boundary: Element,
) {
  if (!(target instanceof Element)) return false;
  const owner = target.closest(GESTURE_OWNERS);
  if (owner && !owner.matches(PANS_WHEN_ZOOMED)) return true;
  for (
    let node: Element | null = target;
    node && node !== boundary;
    node = node.parentElement
  ) {
    if (node instanceof HTMLElement && scrollsHorizontally(node)) return true;
  }
  return editsTextField(target);
}

function reducedMotion() {
  return matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function nextFrame() {
  return new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
}

interface Preview {
  direction: Direction;
  holder: HTMLElement;
  destroy: () => void;
}

export function createPagerSwipe(
  surface: HTMLElement,
  layer: HTMLElement,
  host: PagerHost,
) {
  const velocity = createDragVelocity();
  let tracking = false;
  let active = false;
  let settling = false;
  let committing = false;
  let queued: Direction | null = null;
  let lastDx = 0;
  let lastSide: Direction = 1;
  let hurryCommit: (() => void) | null = null;
  let finishHandOff: (() => void) | null = null;
  let startX = 0;
  let startY = 0;
  let offset = 0;
  let width = 1;
  let direction: Direction = 1;
  let preview: Preview | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function neighbourFor(side: Direction) {
    const neighbours = host.neighbours();
    return side === -1 ? neighbours?.previous : neighbours?.next;
  }

  function dropPreview() {
    if (!preview) return;
    preview.destroy();
    preview.holder.remove();
    preview = null;
  }

  function showPreview(side: Direction) {
    if (preview?.direction === side) return;
    dropPreview();
    if (!neighbourFor(side)) return;
    const holder = document.createElement("div");
    holder.className = "pager-preview";
    layer.append(holder);
    preview = {
      direction: side,
      holder,
      destroy: host.mountPreview(side, holder),
    };
  }

  function render() {
    surface.style.transform = `translate3d(${offset}px, 0, 0)`;
    if (preview) {
      const rest = preview.direction * width;
      preview.holder.style.transform = `translate3d(${rest + offset}px, 0, 0)`;
    }
  }

  function clearStyles() {
    surface.style.removeProperty("transform");
    surface.style.removeProperty("transition");
    surface.classList.remove("pager-swiping");
  }

  function reset() {
    clearTimeout(timer);
    hurryCommit = null;
    queued = null;
    tracking = false;
    active = false;
    settling = false;
    offset = 0;
    clearStyles();
    dropPreview();
  }

  function start(event: TouchEvent) {
    if (event.touches.length !== 1) {
      if (!settling) reset();
      return;
    }
    if (!host.neighbours() || host.blocked()) return;
    const touch = event.touches[0];
    if (startsNearScreenEdge(touch.clientX, window.innerWidth)) return;
    if (ownsHorizontalGesture(event.target, surface)) return;
    if (settling) hurrySettle();
    startX = touch.clientX;
    startY = touch.clientY;
    width = surface.getBoundingClientRect().width || window.innerWidth;
    tracking = true;
    active = false;
    velocity.start(startX, event.timeStamp);
  }

  function move(event: TouchEvent) {
    if (!tracking || event.touches.length !== 1) return;
    const touch = event.touches[0];
    const dx = touch.clientX - startX;
    const dy = touch.clientY - startY;
    if (!active) {
      const axis = classifyAxis(dx, dy);
      if (axis === "pending") return;
      if (axis === "vertical") {
        tracking = false;
        return;
      }
      active = true;
      surface.classList.add("pager-swiping");
    }
    if (event.cancelable) event.preventDefault();
    lastSide = directionOfSwipe(dx);
    velocity.move(touch.clientX, event.timeStamp);
    lastDx = dx;
    if (busy()) return;
    direction = lastSide;
    showPreview(direction);
    offset = pageOffset(dx, width, !!preview);
    render();
  }

  function transition(duration: number) {
    const value = `transform ${duration}ms ${EASING}`;
    surface.style.transition = value;
    if (preview) preview.holder.style.transition = value;
  }

  function busy() {
    return committing || hurryCommit !== null;
  }

  async function settle(commit: boolean, fromGesture = true) {
    if (fromGesture) tracking = false;
    settling = true;
    const duration = reducedMotion() ? 0 : commit ? COMMIT_MS : SPRING_MS;
    transition(duration);
    offset = commit ? -direction * width : 0;
    render();
    if (!commit) {
      timer = setTimeout(reset, duration);
      return;
    }
    hurryCommit = () => {
      clearTimeout(timer);
      hurryCommit = null;
      void finishCommit();
    };
    timer = setTimeout(() => hurryCommit?.(), duration);
  }

  async function finishCommit() {
    committing = true;
    try {
      await host.commit(direction);
      await nextFrame();
      await nextFrame();
    } finally {
      committing = false;
      clearStyles();
      window.dispatchEvent(new Event(ROUTE_SETTLED));
      handOff();
      if (queued) pageAgain(queued);
    }
  }

  function pageAgain(side: Direction) {
    queued = null;
    finishHandOff?.();
    if (!neighbourFor(side)) return;
    direction = side;
    width = surface.getBoundingClientRect().width || window.innerWidth;
    showPreview(side);
    offset = 0;
    render();
    surface.getBoundingClientRect();
    void settle(true, false);
  }

  function hurrySettle() {
    if (hurryCommit) {
      transition(0);
      render();
      hurryCommit();
    } else if (finishHandOff) {
      finishHandOff();
    } else if (!committing) {
      reset();
    }
  }

  function handOff() {
    const leaving = preview;
    preview = null;
    if (!tracking) active = false;
    if (!leaving) {
      settling = false;
      return;
    }
    const finish = () => {
      if (finishHandOff !== finish) return;
      finishHandOff = null;
      leaving.destroy();
      leaving.holder.remove();
      settling = false;
    };
    finishHandOff = finish;
    if (reducedMotion() || tracking) {
      finish();
      return;
    }
    leaving.holder.style.transition = "none";
    leaving.holder.animate([{ opacity: 1 }, { opacity: 0 }], {
      duration: HANDOFF_FADE_MS,
      easing: "ease-out",
      fill: "forwards",
    }).onfinish = finish;
  }

  function end(event: TouchEvent) {
    if (!tracking) return;
    if (!active) {
      tracking = false;
      return;
    }
    if (busy()) {
      tracking = false;
      active = false;
      const flick = pageOffset(lastDx, width, true);
      if (
        event.type !== "touchcancel" &&
        commitsPage(flick, width, velocity.at(event.timeStamp))
      )
        queued = lastSide;
      return;
    }
    const wants = event.type !== "touchcancel" && !!preview;
    void settle(
      wants && commitsPage(offset, width, velocity.at(event.timeStamp)),
    );
  }

  function cancel() {
    if (settling) return;
    reset();
  }

  // While a committed page slides away the surface is off screen, so the next flick lands on its parent.
  const touchRoot = surface.parentElement ?? surface;
  touchRoot.addEventListener("touchstart", start, { passive: true });
  touchRoot.addEventListener("touchmove", move, { passive: false });
  touchRoot.addEventListener("touchend", end);
  touchRoot.addEventListener("touchcancel", end);
  window.addEventListener("blur", cancel);
  window.addEventListener("resize", cancel);

  return {
    destroy() {
      clearTimeout(timer);
      settling = false;
      reset();
      touchRoot.removeEventListener("touchstart", start);
      touchRoot.removeEventListener("touchmove", move);
      touchRoot.removeEventListener("touchend", end);
      touchRoot.removeEventListener("touchcancel", end);
      window.removeEventListener("blur", cancel);
      window.removeEventListener("resize", cancel);
    },
  };
}
