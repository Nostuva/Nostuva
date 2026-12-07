import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
import { MEMORY_LAYOUTS, type MemoryLayout } from "$lib/utils/memoryLayout";
import { pinchDirection, stepLayout } from "./density";
import { shellUi } from "./panelState.svelte";

const NOTE_MS = 1100;

let noteTimer: ReturnType<typeof setTimeout> | undefined;

export function setDensity(layout: MemoryLayout) {
  if (memoryLayout.current === layout) return;
  void memoryLayout.set(layout);
  shellUi.densityNote =
    MEMORY_LAYOUTS.find(entry => entry.id === layout)?.label ?? "";
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => (shellUi.densityNote = ""), NOTE_MS);
}

export function stepDensity(direction: 1 | -1) {
  setDensity(stepLayout(memoryLayout.current, direction));
}

export function pinchDensity() {
  let start = 0;
  let spent = false;

  function span(touches: TouchList) {
    return Math.hypot(
      touches[0].clientX - touches[1].clientX,
      touches[0].clientY - touches[1].clientY,
    );
  }

  function onStart(event: TouchEvent) {
    if (event.touches.length !== 2) return;
    start = span(event.touches);
    spent = false;
  }

  function onMove(event: TouchEvent) {
    if (event.touches.length !== 2 || !start || spent) return;
    const direction = pinchDirection(span(event.touches) / start);
    if (direction === 0) return;
    stepDensity(direction);
    spent = true;
    if (event.cancelable) event.preventDefault();
  }

  function onEnd(event: TouchEvent) {
    if (event.touches.length < 2) start = 0;
  }

  const root = document.documentElement;
  const touchAction = root.style.touchAction;
  root.style.touchAction = "pan-x pan-y";

  window.addEventListener("touchstart", onStart, { passive: true });
  window.addEventListener("touchmove", onMove, { passive: false });
  window.addEventListener("touchend", onEnd, { passive: true });
  window.addEventListener("touchcancel", onEnd, { passive: true });
  return () => {
    root.style.touchAction = touchAction;
    window.removeEventListener("touchstart", onStart);
    window.removeEventListener("touchmove", onMove);
    window.removeEventListener("touchend", onEnd);
    window.removeEventListener("touchcancel", onEnd);
  };
}
