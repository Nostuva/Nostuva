export const WARM_MAX_PIXELS = 50_000_000;
export const ENTRY_QUIET_MS = 900;
export const DECODE_GIVE_UP_MS = 15_000;
const IDLE_TIMEOUT_MS = 600;

const WINDOW_STYLE =
  "position:fixed;top:0;left:0;width:1px;height:1px;overflow:hidden;opacity:0.02;pointer-events:none;z-index:-1";

export function warmable(width: number, height: number): boolean {
  return width > 0 && height > 0 && width * height <= WARM_MAX_PIXELS;
}

export function attachDelay(
  sinceLoadMs: number,
  touching: boolean,
): number | null {
  if (touching) return null;
  return Math.max(0, ENTRY_QUIET_MS - sinceLoadMs);
}

export function createPointerTracker() {
  const down = new Set<number>();
  return {
    press: (id: number) => void down.add(id),
    release: (id: number) => void down.delete(id),
    clear: () => down.clear(),
    get touching() {
      return down.size > 0;
    },
  };
}

const pointers = createPointerTracker();
const releaseListeners = new Set<() => void>();

if (typeof window !== "undefined") {
  window.addEventListener(
    "pointerdown",
    e => pointers.press(e.pointerId),
    true,
  );
  const release = (event: PointerEvent) => {
    pointers.release(event.pointerId);
    for (const listener of releaseListeners) listener();
  };
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", release, true);
  const clearAll = () => {
    pointers.clear();
    for (const listener of releaseListeners) listener();
  };
  window.addEventListener("blur", clearAll);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) clearAll();
  });
}

function whenIdle(run: () => void): () => void {
  if (typeof requestIdleCallback === "function") {
    const handle = requestIdleCallback(run, { timeout: IDLE_TIMEOUT_MS });
    return () => cancelIdleCallback(handle);
  }
  const handle = setTimeout(run, 0);
  return () => clearTimeout(handle);
}

export function keepFullSizeDecoded(source: HTMLImageElement): () => void {
  if (!warmable(source.naturalWidth, source.naturalHeight)) return () => {};
  const copy = source.cloneNode() as HTMLImageElement;
  copy.removeAttribute("class");
  copy.removeAttribute("style");
  copy.removeAttribute("id");
  copy.setAttribute("aria-hidden", "true");
  copy.style.cssText = `display:block;max-width:none;width:${source.naturalWidth}px;height:${source.naturalHeight}px`;
  const holder = document.createElement("div");
  holder.style.cssText = WINDOW_STYLE;
  holder.append(copy);
  const loadedAt = performance.now();
  let alive = true;
  let decoded = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let giveUp: ReturnType<typeof setTimeout> | undefined;
  let cancelIdle: (() => void) | undefined;

  function attach() {
    if (!alive || !decoded) return;
    if (pointers.touching) {
      schedule();
      return;
    }
    document.body.append(holder);
  }

  function schedule() {
    clearTimeout(timer);
    cancelIdle?.();
    if (!alive || !decoded || holder.isConnected) return;
    const wait = attachDelay(performance.now() - loadedAt, pointers.touching);
    if (wait === null) return;
    timer = setTimeout(() => {
      cancelIdle = whenIdle(attach);
    }, wait);
  }

  function stop() {
    alive = false;
    clearTimeout(timer);
    clearTimeout(giveUp);
    cancelIdle?.();
    releaseListeners.delete(schedule);
    copy.removeAttribute("src");
    copy.removeAttribute("srcset");
    holder.remove();
  }

  releaseListeners.add(schedule);
  giveUp = setTimeout(stop, DECODE_GIVE_UP_MS);
  void copy.decode().then(() => {
    clearTimeout(giveUp);
    decoded = true;
    schedule();
  }, stop);
  return stop;
}
