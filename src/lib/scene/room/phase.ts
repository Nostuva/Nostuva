export type RoomPhase = "waiting" | "arrival" | "resting";

export const FPS = 30;
export const CELL_FRAMES = 240;
export const ARRIVAL_CELL_FRAME = 60;
export const OPENING_LOOP_SECONDS = 7;
export const START_DECODED_FRAMES = FPS;
export const CAST_AHEAD_STARTING = 32;
export const CAST_AHEAD_PLAYING = 12;

export function castLookAhead(phase: RoomPhase): number {
  return phase === "arrival" ? CAST_AHEAD_PLAYING : CAST_AHEAD_STARTING;
}
const LONGEST_STEP_SECONDS = 0.1;

export interface RoomTarget {
  undated: boolean;
  count: number;
  seen: boolean;
  motion: boolean;
  castFailed: boolean;
  waitingOnly: boolean;
}

export type RoomGoal = "waiting" | "arrival" | "resting";

export function roomGoal(target: RoomTarget): RoomGoal {
  if (target.waitingOnly || target.undated || target.count > 0)
    return "waiting";
  if (target.seen || !target.motion || target.castFailed) return "resting";
  return "arrival";
}

export type RoomStill = "waiting" | "resting" | "after";

export function openingStill(
  goal: RoomGoal,
  converted: boolean,
  interludeDue: boolean,
): RoomStill | null {
  if (converted) return interludeDue ? null : "after";
  return goal === "resting" ? "resting" : "waiting";
}

export interface ClockFeed {
  running: boolean;
  goal: RoomGoal;
  decodedFrames: number;
}

export interface ClockFrame {
  phase: RoomPhase;
  seconds: number;
  cellFrame: number;
  arrivalFrame: number;
  restSeconds: number;
  finished: boolean;
}

export function cellFrameAt(seconds: number): number {
  const index = Math.round(seconds * FPS) % CELL_FRAMES;
  return index < 0 ? index + CELL_FRAMES : index;
}

function nextCellStart(seconds: number): number {
  const period = CELL_FRAMES / FPS;
  const offset = ARRIVAL_CELL_FRAME / FPS;
  return Math.ceil((seconds - offset) / period) * period + offset;
}

export class RoomClock {
  seconds = OPENING_LOOP_SECONDS;
  phase: RoomPhase = "waiting";
  arrivalSeconds = 0;
  arrivalFrame = 0;
  restSeconds = 0;
  heldFrames = 0;
  shownFrames = 0;
  restedAfterArrival = false;
  private lastShown = false;
  dueFrames = 0;
  private last: number | null = null;

  constructor(private readonly arrivalFrames: number) {}

  pin(frame: Partial<ClockFrame>): void {
    if (frame.seconds !== undefined) this.seconds = frame.seconds;
    if (frame.phase) this.phase = frame.phase;
    if (frame.arrivalFrame !== undefined) {
      this.arrivalFrame = frame.arrivalFrame;
      this.arrivalSeconds = frame.arrivalFrame / FPS;
    }
    if (frame.restSeconds !== undefined) this.restSeconds = frame.restSeconds;
    this.restedAfterArrival = this.phase === "resting";
  }

  advance(now: number, feed: ClockFeed): ClockFrame {
    const step =
      feed.running && this.last !== null
        ? Math.min(LONGEST_STEP_SECONDS, Math.max(0, (now - this.last) / 1000))
        : 0;
    this.last = feed.running ? now : null;
    const before = this.seconds;
    this.seconds += step;
    let finished = false;
    if (feed.goal === "waiting") {
      this.phase = "waiting";
      this.restedAfterArrival = false;
    } else if (this.phase === "waiting" && feed.goal === "resting") {
      this.phase = "resting";
      this.restSeconds = 0;
    } else if (
      this.phase === "resting" &&
      feed.goal === "arrival" &&
      !this.restedAfterArrival
    ) {
      this.phase = "waiting";
    } else if (this.phase === "waiting" && feed.goal === "arrival") {
      const start = nextCellStart(before);
      if (
        feed.running &&
        start <= this.seconds &&
        feed.decodedFrames >= START_DECODED_FRAMES
      )
        this.beginArrival(this.seconds - start);
    } else if (this.phase === "arrival" && feed.goal === "resting") {
      this.phase = "resting";
      this.restedAfterArrival = this.lastShown;
      this.restSeconds = 0;
    } else if (this.phase === "arrival") {
      finished = this.stepArrival(step, feed.decodedFrames);
    } else if (this.phase === "resting") {
      this.restSeconds += step;
    }
    return {
      phase: this.phase,
      seconds: this.seconds,
      cellFrame:
        this.phase === "waiting"
          ? cellFrameAt(this.seconds)
          : ARRIVAL_CELL_FRAME,
      arrivalFrame: this.arrivalFrame,
      restSeconds: this.restSeconds,
      finished,
    };
  }

  private beginArrival(elapsed: number): void {
    this.phase = "arrival";
    this.arrivalSeconds = elapsed;
    this.arrivalFrame = 0;
    this.heldFrames = 0;
    this.shownFrames = 1;
    this.dueFrames = 1;
    this.lastShown = false;
  }

  confirmLastShown(): void {
    this.lastShown = true;
  }

  private stepArrival(step: number, decoded: number): boolean {
    const last = this.arrivalFrames - 1;
    if (this.arrivalFrame >= last && step > 0) {
      if (!this.lastShown) return true;
      this.phase = "resting";
      this.restedAfterArrival = true;
      this.restSeconds = Math.max(
        0,
        this.arrivalSeconds + step - this.arrivalFrames / FPS,
      );
      return false;
    }
    const seconds = this.arrivalSeconds + step;
    const wanted = Math.min(last, Math.floor(seconds * FPS + 1e-6));
    if (wanted === this.arrivalFrame) {
      this.arrivalSeconds = seconds;
      return false;
    }
    this.dueFrames += wanted - this.arrivalFrame;
    if (wanted >= decoded) {
      const held = Math.max(this.arrivalFrame, decoded - 1);
      this.heldFrames += 1;
      this.arrivalSeconds = (held + 0.999) / FPS;
      if (held === this.arrivalFrame) return false;
      this.shownFrames += 1;
      this.arrivalFrame = held;
      return held === last;
    }
    this.arrivalSeconds = seconds;
    this.arrivalFrame = wanted;
    this.shownFrames += 1;
    return wanted === last;
  }
}
