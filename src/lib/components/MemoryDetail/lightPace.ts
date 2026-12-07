export const REST_GAP_MS = 1000 / 15;
export const GLIDE_GAP_MS = 1000 / 30;
export const GLIDE_ENTER = 0.05;
export const CALM_MS = 150;
export const LIGHT_SETTLED = 0.002;
const BREATH_GAP_MS = 500;

export class LightPace {
  gliding = false;
  private next = 0;
  private last = -Infinity;
  private calmSince: number | null = null;
  private pausedSettled = false;

  get breathingOnly() {
    return this.pausedSettled;
  }

  constructor(private readonly floorMs: () => number = () => 0) {}

  steer(change: number, paused: boolean, now: number) {
    const wasGliding = this.gliding;
    const wasBreathing = this.pausedSettled;
    this.pausedSettled = paused && change <= LIGHT_SETTLED;
    if (paused) this.gliding = false;
    else if (change > GLIDE_ENTER) this.gliding = true;
    else if (this.gliding) {
      this.calmSince ??= now;
      if (now - this.calmSince >= CALM_MS) this.gliding = false;
    }
    if (!this.gliding || change > GLIDE_ENTER) this.calmSince = null;
    if ((this.gliding && !wasGliding) || (wasBreathing && !this.pausedSettled))
      this.next = Math.min(this.next, this.last + this.gap());
  }

  gap() {
    const gap = this.pausedSettled
      ? BREATH_GAP_MS
      : this.gliding
        ? GLIDE_GAP_MS
        : REST_GAP_MS;
    return Math.max(gap, this.floorMs());
  }

  due(now: number, slackMs: number) {
    return now >= this.next - slackMs;
  }

  wait(now: number) {
    return Math.max(0, this.next - now);
  }

  drew(now: number) {
    const gap = this.gap();
    this.next = (now - this.next > gap ? now : this.next) + gap;
    this.last = now;
  }

  restart() {
    this.next = 0;
    this.last = -Infinity;
    this.calmSince = null;
    this.pausedSettled = false;
  }
}
