import { NodeSelection } from "@tiptap/pm/state";
import type { EditorView } from "@tiptap/pm/view";
import { blockDragFor, scrollerOf } from "./blockHandles";

const HOLD_MS = 450;
const HOLD_TOLERANCE_PX = 8;
const RELEASE_GUARD_MS = 600;

export interface HoldToLift {
  consumedTap(): boolean;
  destroy(): void;
}

export function holdToLift(
  element: HTMLElement,
  view: EditorView,
  getPos: () => number | undefined,
): HoldToLift {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let start = { x: 0, y: 0 };
  let lifted = false;
  let swallowTap = false;
  let wasFocused = false;
  let guardUntil = 0;
  let heldScroll: { scroller: HTMLElement; top: number } | null = null;

  function keepScroll() {
    if (!heldScroll) return;
    if (blockDragFor(view)?.dragging) {
      heldScroll.top = heldScroll.scroller.scrollTop;
    }
    const { scroller, top } = heldScroll;
    scroller.scrollTop = top;
    requestAnimationFrame(() => {
      if (!blockDragFor(view)?.dragging) scroller.scrollTop = top;
    });
  }

  function keepKeyboardDown() {
    if (wasFocused || view.dom !== document.activeElement) return;
    view.dom.blur();
    keepScroll();
  }

  function clear() {
    clearTimeout(timer);
    timer = undefined;
  }

  function lift(point: { x: number; y: number }) {
    const pos = getPos();
    const node = pos === undefined ? null : view.state.doc.nodeAt(pos);
    const drag = blockDragFor(view);
    if (pos === undefined || !node || !drag || !view.editable) return;
    lifted = true;
    swallowTap = true;
    view.dispatch(
      view.state.tr.setSelection(NodeSelection.create(view.state.doc, pos)),
    );
    drag.lift(
      { pos, node },
      { clientX: point.x, clientY: point.y, pointerType: "touch" },
    );
  }

  function onTouchStart(event: TouchEvent) {
    if (event.touches.length !== 1 || !view.editable) return;
    const touch = event.touches[0];
    start = { x: touch.clientX, y: touch.clientY };
    lifted = false;
    swallowTap = false;
    wasFocused = view.hasFocus();
    const scroller = scrollerOf(view.dom);
    heldScroll = { scroller, top: scroller.scrollTop };
    clear();
    timer = setTimeout(() => {
      timer = undefined;
      lift(start);
    }, HOLD_MS);
  }

  function onTouchMove(event: TouchEvent) {
    const touch = event.touches[0];
    if (!touch) return;
    if (lifted && !event.cancelable) {
      lifted = false;
      blockDragFor(view)?.cancel();
      return;
    }
    if (lifted) {
      event.preventDefault();
      blockDragFor(view)?.move(touch.clientX, touch.clientY);
      return;
    }
    if (
      Math.hypot(touch.clientX - start.x, touch.clientY - start.y) >
      HOLD_TOLERANCE_PX
    ) {
      clear();
    }
  }

  function onTouchEnd(event: TouchEvent) {
    clear();
    if (!lifted) return;
    lifted = false;
    event.preventDefault();
    const drag = blockDragFor(view);
    if (drag?.dragging) {
      const moved = Math.hypot(
        (event.changedTouches[0]?.clientX ?? start.x) - start.x,
        (event.changedTouches[0]?.clientY ?? start.y) - start.y,
      );
      if (moved < HOLD_TOLERANCE_PX) drag.cancel();
      else drag.finish();
    }
    if (heldScroll) heldScroll.top = heldScroll.scroller.scrollTop;
    guardUntil = performance.now() + RELEASE_GUARD_MS;
    keepKeyboardDown();
  }

  function onTouchCancel() {
    clear();
    if (lifted) blockDragFor(view)?.cancel();
    lifted = false;
  }

  function onContextMenu(event: Event) {
    if (timer !== undefined || lifted || swallowTap) event.preventDefault();
    if (lifted) keepKeyboardDown();
  }

  function onFocusIn() {
    if (lifted || performance.now() < guardUntil) keepKeyboardDown();
  }

  element.addEventListener("touchstart", onTouchStart, { passive: true });
  element.addEventListener("touchmove", onTouchMove, { passive: false });
  element.addEventListener("touchend", onTouchEnd, { passive: false });
  element.addEventListener("touchcancel", onTouchCancel);
  element.addEventListener("contextmenu", onContextMenu);
  view.dom.addEventListener("focusin", onFocusIn);

  return {
    consumedTap() {
      const consumed = swallowTap;
      swallowTap = false;
      return consumed;
    },
    destroy() {
      clear();
      element.removeEventListener("touchstart", onTouchStart);
      element.removeEventListener("touchmove", onTouchMove);
      element.removeEventListener("touchend", onTouchEnd);
      element.removeEventListener("touchcancel", onTouchCancel);
      element.removeEventListener("contextmenu", onContextMenu);
      view.dom.removeEventListener("focusin", onFocusIn);
    },
  };
}
