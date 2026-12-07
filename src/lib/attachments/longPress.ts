import type { Attachment } from "svelte/attachments";

interface LongPressOptions {
  onLongPress: (event: PointerEvent) => void;
  durationMs?: number;
  moveTolerancePx?: number;
  disabled?: () => boolean;
}

/**
 * Fires `onLongPress` after holding pointer down without moving. Works for
 * mouse and touch. While a press is pending on touch, text selection and the
 * context menu are suppressed so the hold doesn't fight native selection;
 * after firing, the next click is swallowed.
 */
export function longPress(options: LongPressOptions): Attachment<HTMLElement> {
  const duration = options.durationMs ?? 500;
  const tolerance = options.moveTolerancePx ?? 8;

  return node => {
    let timer: ReturnType<typeof setTimeout> | null = null;
    let startX = 0;
    let startY = 0;
    let fired = false;
    let savedUserSelect = "";

    function suppressSelection() {
      savedUserSelect = node.style.userSelect;
      node.style.userSelect = "none";
      node.style.webkitUserSelect = "none";
    }

    function restoreSelection() {
      node.style.userSelect = savedUserSelect;
      node.style.webkitUserSelect = savedUserSelect;
    }

    function cancel() {
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
        restoreSelection();
      }
    }

    function onPointerDown(event: PointerEvent) {
      if (options.disabled?.()) return;
      if (event.pointerType === "mouse" && event.button !== 0) return;
      startX = event.clientX;
      startY = event.clientY;
      fired = false;
      if (event.pointerType !== "mouse") suppressSelection();
      cancel();
      timer = setTimeout(() => {
        timer = null;
        fired = true;
        restoreSelection();
        options.onLongPress(event);
      }, duration);
    }

    function onPointerMove(event: PointerEvent) {
      if (timer === null) return;
      const dx = event.clientX - startX;
      const dy = event.clientY - startY;
      if (dx * dx + dy * dy > tolerance * tolerance) cancel();
    }

    function onClickCapture(event: MouseEvent) {
      if (!fired) return;
      fired = false;
      event.preventDefault();
      event.stopPropagation();
    }

    function onContextMenu(event: Event) {
      if (timer !== null || fired) event.preventDefault();
    }

    node.addEventListener("pointerdown", onPointerDown);
    node.addEventListener("pointermove", onPointerMove);
    node.addEventListener("pointerup", cancel);
    node.addEventListener("pointercancel", cancel);
    node.addEventListener("click", onClickCapture, true);
    node.addEventListener("contextmenu", onContextMenu);

    return () => {
      cancel();
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("pointermove", onPointerMove);
      node.removeEventListener("pointerup", cancel);
      node.removeEventListener("pointercancel", cancel);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("contextmenu", onContextMenu);
    };
  };
}
