export type Easing = (progress: number) => number;

export const easeOutCubic: Easing = progress => 1 - (1 - progress) ** 3;

export const easeOutQuart: Easing = progress => 1 - (1 - progress) ** 4;

const FLING_TIME_CONSTANT_MS = 325;
const FLING_STOP_SPEED = 0.02;
const WHEEL_TIME_CONSTANT_MS = 110;
const WHEEL_STOP_DISTANCE = 0.5;

type MotionMode = "tween" | "fling" | "glide";

export class StripMotion {
  private frame = 0;
  private mode: MotionMode | null = null;
  private wheelTarget = 0;
  private readonly element: HTMLElement;
  private readonly onRest: () => void;

  constructor(element: HTMLElement, onRest: () => void) {
    this.element = element;
    this.onRest = onRest;
  }

  get active(): boolean {
    return this.frame !== 0;
  }

  stop(): void {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.mode = null;
  }

  tween(to: number, duration: number, easing: Easing): void {
    this.stop();
    const from = this.element.scrollLeft;
    if (duration <= 0 || from === to) {
      this.element.scrollLeft = to;
      this.onRest();
      return;
    }
    this.mode = "tween";
    let startedAt = 0;
    const step = (now: number) => {
      startedAt ||= now;
      const progress = Math.min(1, (now - startedAt) / duration);
      this.element.scrollLeft = from + (to - from) * easing(progress);
      if (progress < 1) {
        this.frame = requestAnimationFrame(step);
        return;
      }
      this.stop();
      this.onRest();
    };
    this.frame = requestAnimationFrame(step);
  }

  fling(velocity: number): void {
    this.stop();
    if (Math.abs(velocity) < FLING_STOP_SPEED) {
      this.onRest();
      return;
    }
    this.mode = "fling";
    const maxScroll = this.element.scrollWidth - this.element.clientWidth;
    let speed = velocity;
    let position = this.element.scrollLeft;
    let previous = 0;
    const step = (now: number) => {
      const elapsed = previous ? now - previous : 16;
      previous = now;
      position = Math.min(maxScroll, Math.max(0, position + speed * elapsed));
      this.element.scrollLeft = position;
      const pinned = position === 0 || position === maxScroll;
      speed *= Math.exp(-elapsed / FLING_TIME_CONSTANT_MS);
      if (pinned || Math.abs(speed) < FLING_STOP_SPEED) {
        this.stop();
        this.onRest();
        return;
      }
      this.frame = requestAnimationFrame(step);
    };
    this.frame = requestAnimationFrame(step);
  }

  glideBy(delta: number): void {
    const maxScroll = this.element.scrollWidth - this.element.clientWidth;
    const gliding = this.mode === "glide";
    const base = gliding ? this.wheelTarget : this.element.scrollLeft;
    this.wheelTarget = Math.min(maxScroll, Math.max(0, base + delta));
    if (gliding) return;
    this.stop();
    this.mode = "glide";
    let position = this.element.scrollLeft;
    let previous = 0;
    const step = (now: number) => {
      const elapsed = previous ? now - previous : 16;
      previous = now;
      const remaining = this.wheelTarget - position;
      if (Math.abs(remaining) < WHEEL_STOP_DISTANCE) {
        this.element.scrollLeft = this.wheelTarget;
        this.stop();
        this.onRest();
        return;
      }
      position += remaining * (1 - Math.exp(-elapsed / WHEEL_TIME_CONSTANT_MS));
      this.element.scrollLeft = position;
      this.frame = requestAnimationFrame(step);
    };
    this.frame = requestAnimationFrame(step);
  }
}
