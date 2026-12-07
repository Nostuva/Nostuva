import type { StripMotion } from "./stripMotion";

export type GestureSource = "none" | "touch" | "drag" | "wheel";

const DRAG_THRESHOLD_PX = 4;
const VELOCITY_WINDOW_MS = 100;
const WHEEL_LINE_PX = 40;

interface PointerSample {
  time: number;
  x: number;
}

interface Callbacks {
  isNearToday: () => boolean;
  onRelease: () => void;
  onDragging: (dragging: boolean) => void;
}

export class StripGestures {
  source: GestureSource = "none";
  held = false;

  private wheelStartedNearToday = false;
  private dragOrigin: { x: number; scroll: number } | null = null;
  private dragging = false;
  private samples: PointerSample[] = [];
  private suppressClick = false;
  private readonly cleanups: Array<() => void> = [];
  private readonly element: HTMLElement;
  private readonly motion: StripMotion;
  private readonly callbacks: Callbacks;

  constructor(element: HTMLElement, motion: StripMotion, callbacks: Callbacks) {
    this.element = element;
    this.motion = motion;
    this.callbacks = callbacks;
    this.attach("wheel", this.handleWheel, { passive: false });
    this.attach("touchstart", this.handleTouchStart, { passive: true });
    this.attach("touchend", this.handleTouchEnd, { passive: true });
    this.attach("touchcancel", this.handleTouchEnd, { passive: true });
    this.attach("pointerdown", this.handlePointerDown);
    this.attach("pointermove", this.handlePointerMove);
    this.attach("pointerup", this.handlePointerEnd);
    this.attach("pointercancel", this.handlePointerEnd);
    this.attach("click", this.handleClick, { capture: true });
  }

  get snapAllowed(): boolean {
    if (this.source === "wheel") return !this.wheelStartedNearToday;
    return this.source !== "none";
  }

  reset(): void {
    this.source = "none";
  }

  destroy(): void {
    this.cleanups.forEach(cleanup => cleanup());
  }

  private attach<K extends keyof HTMLElementEventMap>(
    type: K,
    handler: (event: HTMLElementEventMap[K]) => void,
    options?: AddEventListenerOptions,
  ): void {
    this.element.addEventListener(type, handler, options);
    this.cleanups.push(() =>
      this.element.removeEventListener(type, handler, options),
    );
  }

  private beginWheel(): void {
    if (this.source === "wheel") return;
    this.wheelStartedNearToday = this.callbacks.isNearToday();
    this.source = "wheel";
  }

  private handleWheel = (event: WheelEvent): void => {
    this.beginWheel();
    if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;
    event.preventDefault();
    const unit =
      event.deltaMode === WheelEvent.DOM_DELTA_LINE
        ? WHEEL_LINE_PX
        : event.deltaMode === WheelEvent.DOM_DELTA_PAGE
          ? this.element.clientWidth
          : 1;
    this.motion.glideBy(event.deltaY * unit);
  };

  private handleTouchStart = (): void => {
    this.motion.stop();
    this.source = "touch";
    this.held = true;
  };

  private handleTouchEnd = (): void => {
    this.held = false;
    this.callbacks.onRelease();
  };

  private handlePointerDown = (event: PointerEvent): void => {
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    this.motion.stop();
    this.dragOrigin = { x: event.clientX, scroll: this.element.scrollLeft };
    this.samples = [{ time: event.timeStamp, x: event.clientX }];
  };

  private handlePointerMove = (event: PointerEvent): void => {
    if (!this.dragOrigin) return;
    const travelled = event.clientX - this.dragOrigin.x;
    if (!this.dragging) {
      if (Math.abs(travelled) < DRAG_THRESHOLD_PX) return;
      this.dragging = true;
      this.source = "drag";
      this.held = true;
      this.element.setPointerCapture(event.pointerId);
      this.callbacks.onDragging(true);
    }
    this.element.scrollLeft = this.dragOrigin.scroll - travelled;
    this.samples.push({ time: event.timeStamp, x: event.clientX });
  };

  private handlePointerEnd = (event: PointerEvent): void => {
    if (!this.dragOrigin) return;
    const wasDragging = this.dragging;
    this.dragOrigin = null;
    this.dragging = false;
    if (!wasDragging) return;
    this.suppressClick = true;
    setTimeout(() => (this.suppressClick = false), 0);
    this.held = false;
    this.callbacks.onDragging(false);
    if (this.element.hasPointerCapture(event.pointerId)) {
      this.element.releasePointerCapture(event.pointerId);
    }
    this.motion.fling(this.releaseVelocity(event.timeStamp));
  };

  private releaseVelocity(releasedAt: number): number {
    const recent = this.samples.filter(
      sample => releasedAt - sample.time <= VELOCITY_WINDOW_MS,
    );
    this.samples = [];
    if (recent.length < 2) return 0;
    const first = recent[0];
    const last = recent[recent.length - 1];
    const elapsed = last.time - first.time;
    return elapsed > 0 ? -(last.x - first.x) / elapsed : 0;
  }

  private handleClick = (event: MouseEvent): void => {
    if (!this.suppressClick) return;
    event.preventDefault();
    event.stopPropagation();
  };
}
