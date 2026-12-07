import type { DepthCues } from "./renderer";

export const DEPTH_SWITCHES = [
  ["tilt", "Tilt parallax"],
  ["wind", "Wind by depth"],
  ["mist", "Mist between layers"],
  ["shadow", "Leaf shadows"],
  ["focusFar", "Soft far trees"],
  ["focusNear", "Soft near corner"],
] as const;

export type DepthSwitch = (typeof DEPTH_SWITCHES)[number][0];
export type DepthSwitches = Record<DepthSwitch, boolean>;

export const TILT_MASTER_PX = 12;
const TILT_DEGREES = 20;

export function noSwitches(): DepthSwitches {
  return Object.fromEntries(
    DEPTH_SWITCHES.map(([key]) => [key, false]),
  ) as DepthSwitches;
}

export function cuesFrom(
  switches: DepthSwitches,
  tilt: readonly [number, number],
): DepthCues {
  return {
    tilt: switches.tilt ? tilt : [0, 0],
    windByDepth: switches.wind ? 1 : 0,
    mist: switches.mist ? 1 : 0,
    shadow: switches.shadow ? 1 : 0,
    focusFar: switches.focusFar ? 1 : 0,
    focusNear: switches.focusNear ? 1 : 0,
  };
}

export function tiltFromAngles(
  gamma: number,
  beta: number,
  base: readonly [number, number],
): [number, number] {
  const axis = (value: number) =>
    Math.max(-1, Math.min(1, value / TILT_DEGREES)) * TILT_MASTER_PX;
  return [-axis(gamma - base[0]), -axis(beta - base[1])];
}

export function tiltFromPointer(
  x: number,
  y: number,
  width: number,
  height: number,
): [number, number] {
  const axis = (value: number) =>
    Math.max(-1, Math.min(1, value)) * TILT_MASTER_PX;
  return [-axis((x / width) * 2 - 1), -axis((y / height) * 2 - 1)];
}
