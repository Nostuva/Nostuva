const TAP_SLOP = 12;
const TAP_MAX_MS = 300;
const BACK_CONTROL = "[data-back-control]";

interface DroppedTapOptions {
  windowMs?: number;
  replayAfterMs?: number;
  lateClickMs?: number;
}

interface Touch {
  x: number;
  y: number;
  time: number;
  travel: number;
  inRoot: boolean;
  afterDrag: boolean;
  alone: boolean;
  control: Element | null;
}

interface PendingReplay {
  timer: number;
  control: Element;
  up: PointerEvent;
}

function backControlOf(target: EventTarget | null) {
  return (target as Element | null)?.closest?.(BACK_CONTROL) ?? null;
}

function usable(control: Element, up: PointerEvent) {
  if (!control.isConnected || up.defaultPrevented) return false;
  if (control.hasAttribute("disabled")) return false;
  if (control.getAttribute("aria-disabled") === "true") return false;
  if (control.closest("[inert], [hidden]")) return false;
  if (control.checkVisibility && !control.checkVisibility()) return false;
  const under = document.elementFromPoint(up.clientX, up.clientY);
  return !!under && control.contains(under);
}

export function replayDroppedTaps(
  root: HTMLElement,
  options: DroppedTapOptions = {},
) {
  const windowMs = options.windowMs ?? 500;
  const replayAfterMs = options.replayAfterMs ?? 120;
  const lateClickMs = options.lateClickMs ?? 400;
  const touches = new Map<number, Touch>();
  let dragEndedAt = -Infinity;
  let pending: PendingReplay | null = null;
  let replayed: { control: Element; until: number } | null = null;
  let replaying = false;

  function cancelPending() {
    if (!pending) return;
    window.clearTimeout(pending.timer);
    pending = null;
  }

  function freshInput() {
    cancelPending();
    replayed = null;
  }

  function down(event: PointerEvent) {
    freshInput();
    if (event.pointerType !== "touch") return;
    const alone = touches.size === 0 && event.isPrimary;
    if (!alone) for (const other of touches.values()) other.alone = false;
    touches.set(event.pointerId, {
      x: event.clientX,
      y: event.clientY,
      time: event.timeStamp,
      travel: 0,
      inRoot: root.contains(event.target as Node),
      afterDrag: event.timeStamp - dragEndedAt < windowMs,
      alone,
      control: backControlOf(event.target),
    });
  }

  function move(event: PointerEvent) {
    const touch = touches.get(event.pointerId);
    if (!touch) return;
    touch.travel = Math.max(
      touch.travel,
      Math.hypot(event.clientX - touch.x, event.clientY - touch.y),
    );
  }

  function replay() {
    const current = pending;
    pending = null;
    if (!current || !usable(current.control, current.up)) return;
    replaying = true;
    try {
      (current.control as HTMLElement).click();
    } finally {
      replaying = false;
    }
    replayed = {
      control: current.control,
      until: performance.now() + lateClickMs,
    };
  }

  function up(event: PointerEvent) {
    if (event.pointerType !== "touch") return;
    const touch = touches.get(event.pointerId);
    touches.delete(event.pointerId);
    if (!touch) return;
    const travel = Math.max(
      touch.travel,
      Math.hypot(event.clientX - touch.x, event.clientY - touch.y),
    );
    if (travel > TAP_SLOP) {
      if (touch.inRoot) dragEndedAt = event.timeStamp;
      return;
    }
    const control = touch.control;
    if (!control || !touch.alone || !event.isPrimary || !touch.afterDrag)
      return;
    if (event.timeStamp - touch.time > TAP_MAX_MS) return;
    if (backControlOf(event.target) !== control) return;
    pending = {
      control,
      up: event,
      timer: window.setTimeout(replay, replayAfterMs),
    };
  }

  function cancel(event: PointerEvent) {
    touches.delete(event.pointerId);
  }

  function clicked(event: MouseEvent) {
    if (replaying) return;
    if (pending) {
      cancelPending();
      return;
    }
    if (!replayed) return;
    const late = performance.now() <= replayed.until;
    const same = replayed.control.contains(event.target as Node);
    if (late && same) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
    if (!late || same) replayed = null;
  }

  window.addEventListener("pointerdown", down, true);
  window.addEventListener("pointermove", move, true);
  window.addEventListener("pointerup", up, true);
  window.addEventListener("pointercancel", cancel, true);
  window.addEventListener("click", clicked, true);
  window.addEventListener("keydown", freshInput, true);
  return () => {
    window.removeEventListener("pointerdown", down, true);
    window.removeEventListener("pointermove", move, true);
    window.removeEventListener("pointerup", up, true);
    window.removeEventListener("pointercancel", cancel, true);
    window.removeEventListener("click", clicked, true);
    window.removeEventListener("keydown", freshInput, true);
    cancelPending();
    replayed = null;
  };
}
