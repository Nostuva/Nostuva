import type { Memory } from "$types";

export const FIELD_LIMIT = 28;

export const COMPOSITIONS = [
  "drift",
  "clusters",
  "stack",
  "axis",
  "lights",
  "rings",
  "space-depth",
] as const;

export type CompositionName = (typeof COMPOSITIONS)[number];

export interface Pose {
  u: number;
  v: number;
  z: number;
  o: number;
  s?: number;
  r?: number;
  sway?: number;
  fx?: number;
  exact?: boolean;
  yaw?: number;
  pitch?: number;
  fog?: number;
}

export interface Home {
  u: number;
  v: number;
  z: number;
  i: number;
  n: number;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Ctx {
  t: number;
  now: number;
  rect: Rect;
  unit: number;
  still: boolean;
  travel: number;
  surge: number;
  far: boolean;
  pointer: { x: number; y: number };
  clear: readonly Rect[];
  heightOf?: (id: string) => number;
}

export interface FieldItem {
  id: string;
  memory: Memory;
  order: number;
  rank: number;
  phase: number;
  age: number;
  group: number;
  groupIndex: number;
}

export type PoseFn = (item: FieldItem, home: Home, ctx: Ctx) => Pose;
