import FogEffect from "./FogEffect.svelte";
import KineticSumiPanel from "./KineticSumiPanel.svelte";
import {
  KINETIC_SUMI_DEFAULT_PARAMS,
  KineticSumiController,
  createKineticSumiController,
  createKineticSumiParams,
} from "./kineticSumiState.svelte";

export type AnimationBackground = "fog" | "kinetic-sumi";

export {
  FogEffect,
  KineticSumiPanel,
  KINETIC_SUMI_DEFAULT_PARAMS,
  KineticSumiController,
  createKineticSumiController,
  createKineticSumiParams,
};
export type {
  KineticSumiColorParam,
  KineticSumiNumericParam,
  KineticSumiParams,
} from "./kineticSumiState.svelte";
