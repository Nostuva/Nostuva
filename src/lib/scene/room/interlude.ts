export const BREATH_SECONDS = 2;
export const DARKEN_SECONDS = 3;
export const BLACK_SECONDS = 7;
export const FADE_SECONDS = 2;
const LONGEST_STEP_SECONDS = 0.1;
const SPREAD = 1;

export type InterludeStage =
  "pending" | "breath" | "darken" | "black" | "fade" | "done";

export interface Veil {
  stage: InterludeStage;
  darkness: number;
  cover: number;
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = Math.min(1, Math.max(0, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

export function shadowAt(darkness: number, x: number, y: number): number {
  const inner = 1 - Math.hypot(x - 0.5, y - 0.5) / Math.SQRT1_2;
  return smoothstep(0, 1, darkness * (1 + SPREAD) - inner * SPREAD);
}

export class Interlude {
  stage: InterludeStage;
  private elapsed = 0;
  private readonly blackSeconds: number;

  constructor(watching: boolean) {
    this.stage = watching ? "breath" : "black";
    this.blackSeconds = watching
      ? BLACK_SECONDS - DARKEN_SECONDS
      : BLACK_SECONDS;
  }

  advance(seconds: number, canLeaveBlack = true): Veil {
    let left = Math.min(LONGEST_STEP_SECONDS, Math.max(0, seconds));
    while (left > 0 && this.stage !== "done") {
      const length = this.length();
      const used = Math.min(left, length - this.elapsed);
      this.elapsed += used;
      left -= used;
      if (this.elapsed < length) continue;
      if (this.stage === "black" && !canLeaveBlack) break;
      this.next();
    }
    return this.veil();
  }

  veil(): Veil {
    const t = this.elapsed / Math.max(this.length(), 1e-9);
    switch (this.stage) {
      case "breath":
        return { stage: this.stage, darkness: 0, cover: 0 };
      case "darken":
        return { stage: this.stage, darkness: t, cover: 0 };
      case "black":
        return { stage: this.stage, darkness: 1, cover: 1 };
      case "fade":
        return {
          stage: this.stage,
          darkness: 0,
          cover: 1 - smoothstep(0, 1, t),
        };
      default:
        return { stage: this.stage, darkness: 0, cover: 0 };
    }
  }

  private length(): number {
    return {
      pending: 0,
      breath: BREATH_SECONDS,
      darken: DARKEN_SECONDS,
      black: this.blackSeconds,
      fade: FADE_SECONDS,
      done: 0,
    }[this.stage];
  }

  private next(): void {
    this.elapsed = 0;
    this.stage = (
      {
        pending: "breath",
        breath: "darken",
        darken: "black",
        black: "fade",
        fade: "done",
        done: "done",
      } as const
    )[this.stage];
  }
}

export function curtainLevel(veil: Veil): number {
  switch (veil.stage) {
    case "darken":
      return smoothstep(0, 1, veil.darkness);
    case "black":
      return 1;
    case "fade":
      return veil.cover;
    default:
      return 0;
  }
}
