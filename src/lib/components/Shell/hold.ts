import type { Attachment } from "svelte/attachments";

const HOLD_MS = 480;
const SLOP_PX = 10;

export function hold(
  onHold: (node: HTMLElement) => void,
): Attachment<HTMLElement> {
  return node => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let startX = 0;
    let startY = 0;
    let fired = false;

    function cancel() {
      clearTimeout(timer);
      timer = undefined;
    }

    function down(event: PointerEvent) {
      fired = false;
      if (event.button !== 0) return;
      startX = event.clientX;
      startY = event.clientY;
      timer = setTimeout(() => {
        fired = true;
        onHold(node);
      }, HOLD_MS);
    }

    function move(event: PointerEvent) {
      if (
        timer &&
        Math.hypot(event.clientX - startX, event.clientY - startY) > SLOP_PX
      )
        cancel();
    }

    function click(event: MouseEvent) {
      if (!fired) return;
      fired = false;
      event.preventDefault();
      event.stopImmediatePropagation();
    }

    function swallow(event: Event) {
      if (fired && event.cancelable) event.preventDefault();
    }

    function contextMenu(event: Event) {
      event.preventDefault();
      cancel();
      if (!fired) onHold(node);
      fired = true;
    }

    node.addEventListener("pointerdown", down);
    node.addEventListener("pointermove", move);
    node.addEventListener("pointerup", cancel);
    node.addEventListener("pointercancel", cancel);
    node.addEventListener("pointerleave", cancel);
    node.addEventListener("click", click, true);
    node.addEventListener("touchend", swallow);
    node.addEventListener("mousedown", swallow);
    node.addEventListener("contextmenu", contextMenu);
    return () => {
      cancel();
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", cancel);
      node.removeEventListener("pointercancel", cancel);
      node.removeEventListener("pointerleave", cancel);
      node.removeEventListener("click", click, true);
      node.removeEventListener("touchend", swallow);
      node.removeEventListener("mousedown", swallow);
      node.removeEventListener("contextmenu", contextMenu);
    };
  };
}
