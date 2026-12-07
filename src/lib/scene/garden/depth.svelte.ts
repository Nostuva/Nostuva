import {
  cuesFrom,
  noSwitches,
  type DepthSwitch,
  type DepthSwitches,
} from "./depth";
import type { DepthCues } from "./renderer";

export {
  DEPTH_SWITCHES,
  tiltFromAngles,
  tiltFromPointer,
  type DepthSwitch,
} from "./depth";

const KEY = "nostuva:garden:depth-proof";

function stored(): DepthSwitches {
  try {
    return {
      ...noSwitches(),
      ...JSON.parse(localStorage.getItem(KEY) ?? "{}"),
    };
  } catch {
    return noSwitches();
  }
}

export const depthProof = $state({
  switches: stored(),
  panelOpen: false,
  live: false,
  tilt: [0, 0] as [number, number],
});

type PermissionedOrientation = typeof DeviceOrientationEvent & {
  requestPermission?: () => Promise<string>;
};

export function setDepthSwitch(key: DepthSwitch, on: boolean): void {
  depthProof.switches[key] = on;
  const orientation = globalThis.DeviceOrientationEvent as
    PermissionedOrientation | undefined;
  if (key === "tilt" && on && orientation?.requestPermission)
    void orientation.requestPermission().catch(() => undefined);
  try {
    localStorage.setItem(KEY, JSON.stringify(depthProof.switches));
  } catch {
    return;
  }
}

export function depthCues(): DepthCues {
  return cuesFrom(depthProof.switches, depthProof.tilt);
}
