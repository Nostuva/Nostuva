import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
import { focusedTextEntry } from "$lib/utils/focus";
import {
  keyboardLift,
  nextScrollIntent,
  type ScrollIntent,
} from "./scrollIntent";
import { shellUi } from "./panelState.svelte";

export function trackChrome() {
  let intent: ScrollIntent = {
    condensed: false,
    hidden: false,
    direction: 0,
    travel: 0,
  };
  let last = window.scrollY;
  let frame = 0;
  const viewport = window.visualViewport;

  function settle() {
    frame = 0;
    const y = Math.max(0, window.scrollY);
    intent = nextScrollIntent(intent, {
      y,
      delta: y - last,
      viewportHeight: window.innerHeight,
      documentHeight: document.documentElement.scrollHeight,
    });
    last = y;
    shellUi.condensed = intent.condensed;
    shellUi.hidden = intent.hidden;
  }

  function onScroll() {
    if (!frame) frame = requestAnimationFrame(settle);
  }

  function measureLift() {
    shellUi.lift =
      viewport && focusedTextEntry()
        ? Math.max(
            keyboardLift(
              window.innerHeight,
              viewport.height,
              viewport.offsetTop,
            ),
            keyboardInset.height,
          )
        : 0;
  }

  function onFocusChange() {
    requestAnimationFrame(measureLift);
  }

  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("focusin", onFocusChange);
  window.addEventListener("focusout", onFocusChange);
  viewport?.addEventListener("resize", measureLift);
  viewport?.addEventListener("scroll", measureLift);
  settle();
  measureLift();
  const stopInsetWatch = $effect.root(() => {
    $effect(() => {
      keyboardInset.height;
      measureLift();
    });
  });

  return () => {
    stopInsetWatch();
    cancelAnimationFrame(frame);
    window.removeEventListener("scroll", onScroll);
    window.removeEventListener("focusin", onFocusChange);
    window.removeEventListener("focusout", onFocusChange);
    viewport?.removeEventListener("resize", measureLift);
    viewport?.removeEventListener("scroll", measureLift);
    shellUi.hidden = false;
    shellUi.condensed = false;
    shellUi.lift = 0;
  };
}
