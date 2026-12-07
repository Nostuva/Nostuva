const HIGHLIGHT_MS = 1400;
const WAIT_FOR_ELEMENT_MS = 4000;
const SETTLE_MS = 4000;
const STILL_FRAMES = 8;
const OFF_CENTRE_PX = 60;
const MAX_RESUMES = 3;
const HIGHLIGHT_ATTRIBUTE = "data-setting-highlight";
const USER_INPUT_EVENTS = ["wheel", "touchstart", "pointerdown", "keydown"];
const FOCUS_TARGETS = "button, [role=switch], input, textarea, summary";
const highlightTimers = new Map<HTMLElement, ReturnType<typeof setTimeout>>();

function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function scrollContainer(target: HTMLElement): HTMLElement {
  for (
    let parent = target.parentElement;
    parent && parent !== document.body;
    parent = parent.parentElement
  ) {
    const { overflowY } = getComputedStyle(parent);
    if (overflowY === "auto" || overflowY === "scroll") return parent;
  }
  return document.documentElement;
}

function layoutKey(target: HTMLElement): string {
  const container = scrollContainer(target);
  const inPage = container === document.documentElement;
  const containerTop = inPage ? 0 : container.getBoundingClientRect().top;
  const { top, height } = target.getBoundingClientRect();
  const offset = Math.round(top - containerTop + container.scrollTop);
  return `${offset}:${Math.round(height)}:${container.scrollHeight}`;
}

function distanceFromCentre(target: HTMLElement): number {
  const container = scrollContainer(target);
  const inPage = container === document.documentElement;
  const top = inPage ? 0 : container.getBoundingClientRect().top;
  const height = inPage ? window.innerHeight : container.clientHeight;
  const rect = target.getBoundingClientRect();
  return (rect.top + rect.bottom) / 2 - (top + height / 2);
}

function canScrollToward(target: HTMLElement, distance: number): boolean {
  const container = scrollContainer(target);
  const max = container.scrollHeight - container.clientHeight;
  return distance > 0 ? container.scrollTop < max - 1 : container.scrollTop > 1;
}

function focusControl(target: HTMLElement) {
  if (window.matchMedia("(pointer: coarse)").matches) return;
  const unavailable = target.getAttribute("aria-disabled") === "true";
  if (unavailable && !target.hasAttribute("tabindex")) target.tabIndex = -1;
  const control =
    unavailable || target.matches(FOCUS_TARGETS)
      ? target
      : target.querySelector<HTMLElement>(FOCUS_TARGETS);
  control?.focus({ preventScroll: true });
}

function centre(target: HTMLElement) {
  target.scrollIntoView({
    block: "center",
    behavior: prefersReducedMotion() ? "auto" : "smooth",
  });
}

function keepCentred(target: HTMLElement): () => void {
  let frame = 0;
  let aligned = layoutKey(target);
  let lastScroll = -1;
  let stillFrames = 0;
  let resumes = 0;
  const container = scrollContainer(target);
  const deadline = performance.now() + SETTLE_MS;

  function stoppedShort(): boolean {
    stillFrames = container.scrollTop === lastScroll ? stillFrames + 1 : 0;
    lastScroll = container.scrollTop;
    if (stillFrames < STILL_FRAMES || resumes >= MAX_RESUMES) return false;
    const distance = distanceFromCentre(target);
    return (
      Math.abs(distance) > OFF_CENTRE_PX && canScrollToward(target, distance)
    );
  }

  function follow() {
    if (!target.isConnected || performance.now() > deadline) return stop();
    const current = layoutKey(target);
    if (current !== aligned) {
      aligned = current;
      centre(target);
    } else if (stoppedShort()) {
      resumes++;
      stillFrames = 0;
      centre(target);
    }
    frame = requestAnimationFrame(follow);
  }

  function stop() {
    cancelAnimationFrame(frame);
    for (const name of USER_INPUT_EVENTS) {
      window.removeEventListener(name, stop);
    }
  }

  for (const name of USER_INPUT_EVENTS) {
    window.addEventListener(name, stop, { passive: true });
  }
  centre(target);
  frame = requestAnimationFrame(follow);
  return stop;
}

function highlight(target: HTMLElement) {
  target.setAttribute(HIGHLIGHT_ATTRIBUTE, "");
  clearTimeout(highlightTimers.get(target));
  highlightTimers.set(
    target,
    setTimeout(() => {
      target.removeAttribute(HIGHLIGHT_ATTRIBUTE);
      highlightTimers.delete(target);
    }, HIGHLIGHT_MS),
  );
}

function reveal(target: HTMLElement): () => void {
  target.closest("details")?.setAttribute("open", "");
  const stopCentring = keepCentred(target);
  focusControl(target);
  highlight(target);
  return stopCentring;
}

export function jumpToSetting(anchor: string): () => void {
  const found = document.getElementById(anchor);
  if (found) return reveal(found);
  let stopCentring = () => {};
  const observer = new MutationObserver(() => {
    const target = document.getElementById(anchor);
    if (!target) return;
    observer.disconnect();
    stopCentring = reveal(target);
  });
  observer.observe(document.body, { childList: true, subtree: true });
  const giveUp = setTimeout(() => observer.disconnect(), WAIT_FOR_ELEMENT_MS);
  return () => {
    clearTimeout(giveUp);
    observer.disconnect();
    stopCentring();
  };
}
