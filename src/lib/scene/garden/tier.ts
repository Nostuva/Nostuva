export const CANVAS_TIERS = [1, 0.75, 0.5] as const;
export const SLOW_FRAME_MS = 24;
export const TIER_SAMPLE_FRAMES = 90;
const KEY = "nostuva:garden:canvas-tier";
const HALF_SCALE_ROUNDING = 0.002;

export function readTier(store: Pick<Storage, "getItem"> | null): number {
  const stored = Number(store?.getItem(KEY));
  return Number.isInteger(stored) && stored > 0 && stored < CANVAS_TIERS.length
    ? stored
    : 0;
}

export function writeTier(
  store: Pick<Storage, "setItem"> | null,
  tier: number,
): void {
  try {
    store?.setItem(KEY, String(tier));
  } catch (error) {
    console.warn("garden canvas tier was not saved", error);
  }
}

export function judgedTier(tier: number, intervals: readonly number[]): number {
  if (intervals.length < TIER_SAMPLE_FRAMES) return tier;
  const sorted = [...intervals].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)];
  return median > SLOW_FRAME_MS
    ? Math.min(tier + 1, CANVAS_TIERS.length - 1)
    : tier;
}

export const TIER_WARMUP_FRAMES = 30;

type TierStore = Pick<Storage, "getItem" | "setItem">;

export class CanvasTier {
  tier: number;
  private stored: number;
  private seen = 0;
  private intervals: number[] = [];

  constructor(private readonly store: TierStore | null) {
    this.stored = readTier(store);
    this.tier = Math.max(0, this.stored - 1);
  }

  sample(interval: number): boolean {
    if (this.intervals.length >= TIER_SAMPLE_FRAMES) return false;
    if (++this.seen <= TIER_WARMUP_FRAMES) return false;
    this.intervals.push(interval);
    if (this.intervals.length < TIER_SAMPLE_FRAMES) return false;
    const judged = judgedTier(this.tier, this.intervals);
    if (judged !== this.stored) writeTier(this.store, (this.stored = judged));
    if (judged === this.tier) return false;
    this.tier = judged;
    this.intervals = [];
    return true;
  }

  restart(): void {
    this.intervals = [];
  }
}

export function mipLevel(canvasPerMaster: number): number {
  const level = Math.log2(0.5 / canvasPerMaster);
  return level > HALF_SCALE_ROUNDING ? level : 0;
}
