export interface Span {
  min: number;
  max: number;
}

export interface GhostStyle {
  count: number;
  minCount: number;
  width: Span;
  band: Span;
  approach: number;
  fog: number;
  yaw: number;
  pitch: number;
  roll: number;
  drift: number;
  sway: number;
  color: readonly [number, number, number];
  peak: number;
  hot: number;
  lineWidth: number;
  tail: number;
  penRadius: number;
  penGlow: number;
  period: Span;
  trace: Span;
  hold: Span;
  fade: Span;
  litGain: number;
}

export const GHOST_STYLE: GhostStyle = {
  count: 20,
  minCount: 12,
  width: { min: 0.58, max: 1 },
  band: { min: 4, max: 15 },
  approach: 0.22,
  fog: 0.07,
  yaw: 26,
  pitch: 14,
  roll: 5,
  drift: 1,
  sway: 1,
  color: [196, 222, 240],
  peak: 0.44,
  hot: 0.9,
  lineWidth: 1,
  tail: 0.06,
  penRadius: 9,
  penGlow: 0.8,
  period: { min: 33, max: 37 },
  trace: { min: 9, max: 13 },
  hold: { min: 4, max: 6 },
  fade: { min: 7, max: 10 },
  litGain: 1.8,
};
