import { createDragVelocity, shouldDismiss } from "./dragGesture";

interface EdgeSwipeOptions {
  enabled(): boolean;
  blocked(): boolean;
  back(): Promise<void> | void;
}

export function createEdgeSwipe(
  page: HTMLElement,
  underlay: HTMLElement,
  options: EdgeSwipeOptions,
) {
  const velocity = createDragVelocity();
  let tracking = false;
  let active = false;
  let settling = false;
  let startX = 0;
  let startY = 0;
  let distance = 0;
  let width = 1;
  let timer: ReturnType<typeof setTimeout> | undefined;
  type Preview = {
    node: HTMLElement;
    scroll: { node: HTMLElement; top: number; left: number }[];
  };
  let preview: Preview | null = null;
  let previews: (Preview | null)[] = [];

  function render() {
    const progress = Math.min(1, distance / width);
    page.style.transform = `translate3d(${distance}px, 0, 0)`;
    underlay.style.transform = `translate3d(${(progress - 1) * width * 0.25}px, 0, 0)`;
    underlay.style.setProperty("--back-dim", String((1 - progress) * 0.35));
  }

  function reset() {
    clearTimeout(timer);
    tracking = false;
    active = false;
    settling = false;
    distance = 0;
    page.style.removeProperty("transform");
    page.style.removeProperty("transition");
    page.classList.remove("edge-swiping");
    underlay.style.removeProperty("transition");
    underlay.hidden = true;
  }

  function clearPreview() {
    preview?.node.remove();
    preview = null;
    previews = [];
  }

  function rewind(count: number) {
    preview?.node.remove();
    previews.splice(Math.max(0, previews.length - count));
    preview = previews.at(-1) ?? null;
    if (preview) underlay.prepend(preview.node);
  }

  function capture(sensitive = false) {
    preview?.node.remove();
    if (sensitive) {
      clearPreview();
      previews.push(null);
      return;
    }
    const node = page.cloneNode(true) as HTMLElement;
    const originals = [page, ...page.querySelectorAll<HTMLElement>("*")];
    const copies = [node, ...node.querySelectorAll<HTMLElement>("*")];
    const scroll = originals.flatMap((original, index) =>
      original.scrollTop || original.scrollLeft
        ? [
            {
              node: copies[index],
              top: original.scrollTop,
              left: original.scrollLeft,
            },
          ]
        : [],
    );
    preview = { node, scroll };
    previews.push(preview);
    if (previews.length > 8) previews.shift();
    node.inert = true;
    node.setAttribute("aria-hidden", "true");
    node.removeAttribute("style");
    node.querySelectorAll("[id]").forEach(node => node.removeAttribute("id"));
    node
      .querySelectorAll(
        "input, textarea, [contenteditable], .sheet-layer, iframe, video, audio",
      )
      .forEach(node => node.remove());
    underlay.prepend(node);
  }

  function start(event: TouchEvent) {
    if (event.touches.length !== 1) {
      reset();
      return;
    }
    if (
      !options.enabled() ||
      options.blocked() ||
      settling ||
      event.touches.length !== 1
    )
      return;
    const touch = event.touches[0];
    if (touch.clientX > 20) return;
    if (
      (event.target as Element)?.closest(
        "input, textarea, select, [contenteditable=true]",
      )
    )
      return;
    startX = touch.clientX;
    startY = touch.clientY;
    width = page.getBoundingClientRect().width;
    tracking = true;
    velocity.start(startX, event.timeStamp);
  }

  function move(event: TouchEvent) {
    if (!tracking || event.touches.length !== 1) return;
    const touch = event.touches[0];
    const dx = touch.clientX - startX;
    const dy = touch.clientY - startY;
    if (!active) {
      if ((Math.abs(dy) > Math.abs(dx) && Math.abs(dy) > 6) || dx < -6) {
        tracking = false;
        return;
      }
      if (dx < 6) return;
      active = true;
      page.classList.add("edge-swiping");
      underlay.hidden = false;
      for (const offset of preview?.scroll ?? []) {
        offset.node.scrollTop = offset.top;
        offset.node.scrollLeft = offset.left;
      }
    }
    if (event.cancelable) event.preventDefault();
    distance = Math.min(width, Math.max(0, dx));
    velocity.move(touch.clientX, event.timeStamp);
    render();
  }

  async function settle(back: boolean) {
    tracking = false;
    settling = true;
    const reducedMotion = matchMedia(
      "(prefers-reduced-motion: reduce)",
    ).matches;
    const duration = reducedMotion ? 0 : 240;
    page.style.transition =
      underlay.style.transition = `transform ${duration}ms cubic-bezier(0.2, 0.8, 0.2, 1)`;
    distance = back ? width : 0;
    render();
    timer = setTimeout(async () => {
      try {
        if (back) await options.back();
      } finally {
        reset();
      }
    }, duration);
  }

  function end(event: TouchEvent) {
    if (!tracking) return;
    if (!active) {
      reset();
      return;
    }
    const back =
      event.type !== "touchcancel" &&
      shouldDismiss(distance, width, velocity.at(event.timeStamp), 0.35);
    void settle(back);
  }

  function cancel() {
    reset();
    clearPreview();
  }

  const onVisibilityChange = () => {
    if (document.hidden) cancel();
  };
  document.addEventListener("visibilitychange", onVisibilityChange);
  page.addEventListener("touchstart", start, { passive: true });
  page.addEventListener("touchmove", move, { passive: false });
  page.addEventListener("touchend", end);
  page.addEventListener("touchcancel", end);
  window.addEventListener("blur", cancel);
  window.addEventListener("resize", reset);

  return {
    capture,
    rewind,
    reset,
    clearPreview,
    destroy() {
      cancel();
      page.removeEventListener("touchstart", start);
      page.removeEventListener("touchmove", move);
      page.removeEventListener("touchend", end);
      page.removeEventListener("touchcancel", end);
      window.removeEventListener("blur", cancel);
      window.removeEventListener("resize", reset);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    },
  };
}
