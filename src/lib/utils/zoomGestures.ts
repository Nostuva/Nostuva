import { isTextEntry } from "./focus";
import { layerStack } from "./layerStack";

export interface ZoomChange {
  x: number;
  y: number;
  ratio: number;
  dx: number;
  dy: number;
  dratio: number;
  pointers: number;
  cancelable: boolean;
}

export interface ZoomGestureSink {
  zoomed(): boolean;
  begin(x: number, y: number, pointers: number): void;
  change(change: ZoomChange): void;
  end(velocity: { x: number; y: number } | null): void;
  toggle(x: number, y: number): void;
  wheelPan?(dx: number, dy: number): void;
}

export interface ZoomGestureOptions {
  touchPan: boolean;
  mouseDrag?(event: MouseEvent): boolean;
  mousePanAtFit?: boolean;
  doubleTap?(event: Event): boolean;
}

export type ZoomKey = "in" | "out" | "reset";

interface Point {
  x: number;
  y: number;
}

interface Sample extends Point {
  time: number;
}

const TAP_MS = 260;
const TAP_SLOP = 10;
export const DOUBLE_TAP_MS = 320;
export const DOUBLE_TAP_SLOP = 36;
const WHEEL_IDLE_MS = 140;
const VELOCITY_WINDOW_MS = 90;
const NOTCH_DELTA = 40;
const NOTCH_RATE = 0.0015;
const SMOOTH_RATE = 0.01;
const DUPLICATE_DOUBLE_CLICK_MS = 600;

function keysAvailable(event: KeyboardEvent, allowOverlay = false) {
  if (event.altKey || event.isComposing || event.defaultPrevented) return false;
  if (isTextEntry(event.target as Element | null)) return false;
  if (isTextEntry(document.activeElement)) return false;
  return (
    allowOverlay ||
    layerStack.overlays === 0 ||
    layerStack.topKind() === "imageZoom"
  );
}

export function zoomKey(
  event: KeyboardEvent,
  allowOverlay = false,
): ZoomKey | null {
  if (!keysAvailable(event, allowOverlay)) return null;
  if (event.key === "+" || event.key === "=") return "in";
  if (event.key === "-" || event.key === "_") return "out";
  if (event.key === "0") return "reset";
  return null;
}

const PAN_KEYS: Record<string, Point> = {
  ArrowLeft: { x: 1, y: 0 },
  ArrowRight: { x: -1, y: 0 },
  ArrowUp: { x: 0, y: 1 },
  ArrowDown: { x: 0, y: -1 },
};

export function panKey(event: KeyboardEvent): Point | null {
  if (event.ctrlKey || event.metaKey || event.shiftKey) return null;
  if (!keysAvailable(event)) return null;
  return PAN_KEYS[event.key] ?? null;
}

export function wheelDelta(event: WheelEvent) {
  const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 400 : 1;
  return { x: event.deltaX * unit, y: event.deltaY * unit };
}

export function wheelRatio(deltaY: number) {
  const rate = Math.abs(deltaY) >= NOTCH_DELTA ? NOTCH_RATE : SMOOTH_RATE;
  return Math.exp(-deltaY * rate);
}

function centroidOf(points: Point[]): Point {
  const sum = points.reduce(
    (total, point) => ({ x: total.x + point.x, y: total.y + point.y }),
    { x: 0, y: 0 },
  );
  return { x: sum.x / points.length, y: sum.y / points.length };
}

function spreadOf(points: Point[], centre: Point) {
  if (points.length < 2) return 0;
  const radius = points.reduce(
    (total, point) =>
      total + Math.hypot(point.x - centre.x, point.y - centre.y),
    0,
  );
  return (2 * radius) / points.length;
}

function velocityOf(samples: Sample[], now: number) {
  const recent = samples.filter(
    sample => now - sample.time <= VELOCITY_WINDOW_MS,
  );
  const first = recent[0];
  const last = recent.at(-1);
  if (!first || !last || last.time <= first.time) return { x: 0, y: 0 };
  const span = last.time - first.time;
  return { x: (last.x - first.x) / span, y: (last.y - first.y) / span };
}

export function attachZoomGestures(
  target: HTMLElement,
  sink: ZoomGestureSink,
  options: ZoomGestureOptions,
) {
  const touches = new Map<number, Point>();
  const touchOptions = { capture: true, passive: false } as const;
  const relays = new Map<number, Element>();
  let session: {
    pointers: number;
    spread: number;
    last: Point;
    lastRatio: number;
    samples: Sample[];
  } | null = null;
  let tap: (Point & { time: number; moved: boolean }) | null = null;
  let lastTap: (Point & { time: number }) | null = null;
  let lastTouchToggle = 0;
  let mouse: Point | null = null;
  let wheel: { last: Point; ratio: number; timer: number } | null = null;
  let gesture: { last: Point; ratio: number } | null = null;

  function currentPoints() {
    return [...touches.values()];
  }

  function stopSession(velocity: { x: number; y: number } | null) {
    if (!session) return;
    session = null;
    sink.end(velocity);
  }

  function startSession(now: number) {
    stopSession(null);
    const points = currentPoints();
    const count = points.length;
    const wantsPan = count === 1 && options.touchPan && sink.zoomed();
    if (count < 2 && !wantsPan) return;
    const centre = centroidOf(points);
    session = {
      pointers: count,
      spread: spreadOf(points, centre) || 1,
      last: centre,
      lastRatio: 1,
      samples: [{ ...centre, time: now }],
    };
    sink.begin(centre.x, centre.y, count);
  }

  function moveSession(event: TouchEvent) {
    if (!session) return;
    const points = currentPoints();
    if (points.length !== session.pointers) return;
    const centre = centroidOf(points);
    const ratio =
      session.pointers > 1 ? spreadOf(points, centre) / session.spread : 1;
    if (event.cancelable) event.preventDefault();
    session.samples.push({ ...centre, time: event.timeStamp });
    session.samples = session.samples.filter(
      sample => event.timeStamp - sample.time <= VELOCITY_WINDOW_MS * 2,
    );
    sink.change({
      x: centre.x,
      y: centre.y,
      ratio,
      dx: centre.x - session.last.x,
      dy: centre.y - session.last.y,
      dratio: ratio / session.lastRatio,
      pointers: session.pointers,
      cancelable: event.cancelable,
    });
    session.last = centre;
    session.lastRatio = ratio;
  }

  function relayTouch(event: TouchEvent) {
    if (target.contains(event.currentTarget as Node)) return;
    if (event.type === "touchmove") touchMove(event);
    else touchEnd(event);
  }

  const relay = relayTouch as EventListener;

  function watchTouchNode(identifier: number, node: EventTarget | null) {
    if (!(node instanceof Element) || node === target) return;
    relays.set(identifier, node);
    node.addEventListener("touchmove", relay, touchOptions);
    node.addEventListener("touchend", relay, touchOptions);
    node.addEventListener("touchcancel", relay, touchOptions);
  }

  function unwatchTouchNode(identifier: number) {
    const node = relays.get(identifier);
    if (!node) return;
    relays.delete(identifier);
    if ([...relays.values()].includes(node)) return;
    node.removeEventListener("touchmove", relay, touchOptions);
    node.removeEventListener("touchend", relay, touchOptions);
    node.removeEventListener("touchcancel", relay, touchOptions);
  }

  function touchStart(event: TouchEvent) {
    for (const touch of event.changedTouches) {
      touches.set(touch.identifier, { x: touch.clientX, y: touch.clientY });
      // A page re-render removes the node a touch began on and later events then skip the surface
      watchTouchNode(touch.identifier, touch.target);
    }
    if (touches.size === 1) {
      const touch = event.changedTouches[0];
      tap = {
        x: touch.clientX,
        y: touch.clientY,
        time: event.timeStamp,
        moved: false,
      };
    } else {
      tap = null;
    }
    startSession(event.timeStamp);
  }

  function touchMove(event: TouchEvent) {
    for (const touch of event.changedTouches) {
      if (touches.has(touch.identifier)) {
        touches.set(touch.identifier, { x: touch.clientX, y: touch.clientY });
      }
    }
    if (tap && !tap.moved) {
      const touch = event.changedTouches[0];
      if (Math.hypot(touch.clientX - tap.x, touch.clientY - tap.y) > TAP_SLOP) {
        tap.moved = true;
      }
    }
    moveSession(event);
  }

  function finishTap(event: TouchEvent) {
    const finished = tap;
    tap = null;
    if (!finished || finished.moved || touches.size > 0) return;
    if (event.timeStamp - finished.time > TAP_MS) {
      lastTap = null;
      return;
    }
    const wasDouble =
      lastTap &&
      event.timeStamp - lastTap.time < DOUBLE_TAP_MS &&
      Math.hypot(finished.x - lastTap.x, finished.y - lastTap.y) <
        DOUBLE_TAP_SLOP;
    if (!wasDouble) {
      lastTap = { x: finished.x, y: finished.y, time: event.timeStamp };
      return;
    }
    lastTap = null;
    if (options.doubleTap && !options.doubleTap(event)) return;
    if (event.cancelable) event.preventDefault();
    lastTouchToggle = event.timeStamp;
    sink.toggle(finished.x, finished.y);
  }

  function touchEnd(event: TouchEvent) {
    const finished = session;
    for (const touch of event.changedTouches) {
      touches.delete(touch.identifier);
      unwatchTouchNode(touch.identifier);
    }
    if (event.type === "touchcancel") {
      tap = null;
      lastTap = null;
    } else {
      finishTap(event);
    }
    if (!finished) return;
    if (touches.size === 0) {
      const velocity =
        event.type === "touchcancel"
          ? null
          : velocityOf(finished.samples, event.timeStamp);
      stopSession(velocity);
      return;
    }
    startSession(event.timeStamp);
  }

  function mouseDown(event: MouseEvent) {
    if (event.detail >= 2 && options.doubleTap?.(event) !== false) {
      if (event.button === 0) event.preventDefault();
      return;
    }
    if (event.button !== 0 && event.button !== 1) return;
    if (!sink.zoomed() && !options.mousePanAtFit) return;
    if (options.mouseDrag && !options.mouseDrag(event)) return;
    event.preventDefault();
    mouse = { x: event.clientX, y: event.clientY };
    sink.begin(event.clientX, event.clientY, 1);
    window.addEventListener("mousemove", mouseMove, true);
    window.addEventListener("mouseup", mouseUp, true);
    window.addEventListener("blur", mouseUp);
  }

  function mouseMove(event: MouseEvent) {
    if (!mouse) return;
    if (event.buttons === 0) {
      mouseUp();
      return;
    }
    sink.change({
      x: event.clientX,
      y: event.clientY,
      ratio: 1,
      dx: event.clientX - mouse.x,
      dy: event.clientY - mouse.y,
      dratio: 1,
      pointers: 1,
      cancelable: true,
    });
    mouse = { x: event.clientX, y: event.clientY };
  }

  function mouseUp() {
    window.removeEventListener("mousemove", mouseMove, true);
    window.removeEventListener("mouseup", mouseUp, true);
    window.removeEventListener("blur", mouseUp);
    if (!mouse) return;
    mouse = null;
    sink.end(null);
  }

  function doubleClick(event: MouseEvent) {
    if (event.timeStamp - lastTouchToggle < DUPLICATE_DOUBLE_CLICK_MS) return;
    if (options.doubleTap && !options.doubleTap(event)) return;
    event.preventDefault();
    sink.toggle(event.clientX, event.clientY);
  }

  function endWheel() {
    if (!wheel) return;
    wheel = null;
    sink.end(null);
  }

  function onWheel(event: WheelEvent) {
    const delta = wheelDelta(event);
    if (event.ctrlKey || event.metaKey) {
      event.preventDefault();
      const factor = wheelRatio(delta.y);
      if (!wheel) {
        wheel = {
          last: { x: event.clientX, y: event.clientY },
          ratio: 1,
          timer: 0,
        };
        sink.begin(event.clientX, event.clientY, 2);
      }
      wheel.ratio *= factor;
      sink.change({
        x: event.clientX,
        y: event.clientY,
        ratio: wheel.ratio,
        dx: event.clientX - wheel.last.x,
        dy: event.clientY - wheel.last.y,
        dratio: factor,
        pointers: 2,
        cancelable: true,
      });
      wheel.last = { x: event.clientX, y: event.clientY };
      window.clearTimeout(wheel.timer);
      wheel.timer = window.setTimeout(endWheel, WHEEL_IDLE_MS);
      return;
    }
    if (!sink.wheelPan || !sink.zoomed()) return;
    event.preventDefault();
    const horizontal = event.shiftKey && delta.x === 0;
    sink.wheelPan(horizontal ? -delta.y : -delta.x, horizontal ? 0 : -delta.y);
  }

  function gestureStart(event: Event) {
    const { clientX, clientY } = event as MouseEvent;
    event.preventDefault();
    gesture = { last: { x: clientX, y: clientY }, ratio: 1 };
    sink.begin(clientX, clientY, 2);
  }

  function gestureChange(event: Event) {
    if (!gesture) return;
    const { clientX, clientY } = event as MouseEvent;
    const { scale } = event as Event & { scale: number };
    event.preventDefault();
    sink.change({
      x: clientX,
      y: clientY,
      ratio: scale,
      dx: clientX - gesture.last.x,
      dy: clientY - gesture.last.y,
      dratio: scale / gesture.ratio,
      pointers: 2,
      cancelable: true,
    });
    gesture = { last: { x: clientX, y: clientY }, ratio: scale };
  }

  function gestureEnd(event: Event) {
    if (!gesture) return;
    event.preventDefault();
    gesture = null;
    sink.end(null);
  }

  target.addEventListener("touchstart", touchStart, touchOptions);
  target.addEventListener("touchmove", touchMove, touchOptions);
  target.addEventListener("touchend", touchEnd, touchOptions);
  target.addEventListener("touchcancel", touchEnd, touchOptions);
  target.addEventListener("mousedown", mouseDown, true);
  target.addEventListener("dblclick", doubleClick, true);
  target.addEventListener("wheel", onWheel, { passive: false });
  const safari = "GestureEvent" in window;
  if (safari) {
    target.addEventListener("gesturestart", gestureStart);
    target.addEventListener("gesturechange", gestureChange);
    target.addEventListener("gestureend", gestureEnd);
  }

  return () => {
    target.removeEventListener("touchstart", touchStart, touchOptions);
    target.removeEventListener("touchmove", touchMove, touchOptions);
    target.removeEventListener("touchend", touchEnd, touchOptions);
    target.removeEventListener("touchcancel", touchEnd, touchOptions);
    target.removeEventListener("mousedown", mouseDown, true);
    target.removeEventListener("dblclick", doubleClick, true);
    target.removeEventListener("wheel", onWheel);
    if (safari) {
      target.removeEventListener("gesturestart", gestureStart);
      target.removeEventListener("gesturechange", gestureChange);
      target.removeEventListener("gestureend", gestureEnd);
    }
    window.removeEventListener("mousemove", mouseMove, true);
    window.removeEventListener("mouseup", mouseUp, true);
    window.removeEventListener("blur", mouseUp);
    for (const identifier of [...relays.keys()]) unwatchTouchNode(identifier);
    if (wheel) window.clearTimeout(wheel.timer);
    stopSession(null);
    if (mouse) sink.end(null);
    if (wheel || gesture) sink.end(null);
  };
}
