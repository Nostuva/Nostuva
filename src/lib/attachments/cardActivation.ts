import type { Attachment } from "svelte/attachments";

export type ActivationOrigin = "touch" | "mouse" | "keyboard";

export type Activation = {
  element: HTMLElement;
  origin: ActivationOrigin;
  x: number;
  y: number;
};

export type CardActivationOptions = {
  onActivate: (activation: Activation) => void;
  enabled?: () => boolean;
  holdMs?: number;
  slopPx?: number;
};

const HOLD_MS = 450;
const SLOP_PX = 10;
const VIBRATE_MS = 12;

export function cardActivation(
  options: CardActivationOptions,
): Attachment<HTMLElement> {
  const {
    onActivate,
    enabled = () => true,
    holdMs = HOLD_MS,
    slopPx = SLOP_PX,
  } = options;

  return element => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    let startX = 0;
    let startY = 0;
    let touchActivated = false;

    function cancelHold() {
      if (timer) clearTimeout(timer);
      timer = null;
    }

    function activateByTouch() {
      timer = null;
      touchActivated = true;
      navigator.vibrate?.(VIBRATE_MS);
      onActivate({ element, origin: "touch", x: startX, y: startY });
    }

    function onPointerDown(event: PointerEvent) {
      touchActivated = false;
      if (event.pointerType === "mouse" || !event.isPrimary || !enabled()) {
        return;
      }
      startX = event.clientX;
      startY = event.clientY;
      cancelHold();
      timer = setTimeout(activateByTouch, holdMs);
    }

    function onPointerMove(event: PointerEvent) {
      if (!timer) return;
      if (Math.hypot(event.clientX - startX, event.clientY - startY) > slopPx) {
        cancelHold();
      }
    }

    function onClickCapture(event: MouseEvent) {
      if (!touchActivated) return;
      touchActivated = false;
      event.preventDefault();
      event.stopImmediatePropagation();
    }

    function onContextMenu(event: MouseEvent) {
      event.preventDefault();
      if (touchActivated || !enabled()) return;
      cancelHold();
      const fromTouch = (event as PointerEvent).pointerType === "touch";
      touchActivated = fromTouch;
      onActivate({
        element,
        origin: fromTouch ? "touch" : "mouse",
        x: event.clientX,
        y: event.clientY,
      });
    }

    function onKeyDown(event: KeyboardEvent) {
      const opensMenu =
        event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
      if (!opensMenu || event.target !== element || !enabled()) return;
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      onActivate({
        element,
        origin: "keyboard",
        x: rect.left + rect.width / 2,
        y: rect.top + rect.height / 2,
      });
    }

    element.addEventListener("pointerdown", onPointerDown);
    element.addEventListener("pointermove", onPointerMove);
    element.addEventListener("pointerup", cancelHold);
    element.addEventListener("pointercancel", cancelHold);
    element.addEventListener("pointerleave", cancelHold);
    element.addEventListener("click", onClickCapture, true);
    element.addEventListener("contextmenu", onContextMenu);
    element.addEventListener("keydown", onKeyDown);

    return () => {
      cancelHold();
      element.removeEventListener("pointerdown", onPointerDown);
      element.removeEventListener("pointermove", onPointerMove);
      element.removeEventListener("pointerup", cancelHold);
      element.removeEventListener("pointercancel", cancelHold);
      element.removeEventListener("pointerleave", cancelHold);
      element.removeEventListener("click", onClickCapture, true);
      element.removeEventListener("contextmenu", onContextMenu);
      element.removeEventListener("keydown", onKeyDown);
    };
  };
}
