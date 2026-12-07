export interface KineticSumiParams {
  seed: number;
  filamentRate: number;
  travelSpeed: number;
  wander: number;
  lineLifetime: number;
  branchChance: number;
  nodeChance: number;
  splatterDensity: number;
  inkWeight: number;
  vignetteStrength: number;
  lightPoolStrength: number;
  colorHighlight: string;
  colorShadow: string;
  colorInk: string;
}

export type KineticSumiNumericParam = {
  [Key in keyof KineticSumiParams]: KineticSumiParams[Key] extends number
    ? Key
    : never;
}[keyof KineticSumiParams];

export type KineticSumiColorParam = {
  [Key in keyof KineticSumiParams]: KineticSumiParams[Key] extends string
    ? Key
    : never;
}[keyof KineticSumiParams];

export const KINETIC_SUMI_DEFAULT_PARAMS: KineticSumiParams = {
  seed: 12345,
  filamentRate: 2.2,
  travelSpeed: 2.6,
  wander: 0.052,
  lineLifetime: 640,
  branchChance: 0.028,
  nodeChance: 0.009,
  splatterDensity: 0.08,
  inkWeight: 1.24,
  vignetteStrength: 0.15,
  lightPoolStrength: 0.68,
  colorHighlight: "#a7a6a1",
  colorShadow: "#11110f",
  colorInk: "#050505",
};

export function createKineticSumiParams(): KineticSumiParams {
  return { ...KINETIC_SUMI_DEFAULT_PARAMS };
}

export class KineticSumiController {
  params = $state<KineticSumiParams>(createKineticSumiParams());
  paused = $state(false);
  clearRevision = $state(0);
  resetRevision = $state(0);

  setSeed(seed: number) {
    if (!Number.isFinite(seed)) return;
    this.params.seed = Math.max(1, Math.floor(seed));
    this.resetRevision += 1;
  }

  previousSeed() {
    this.setSeed(Math.max(1, this.params.seed - 1));
  }

  nextSeed() {
    this.setSeed(this.params.seed + 1);
  }

  randomSeed() {
    this.setSeed(Math.floor(Math.random() * 999999) + 1);
  }

  setNumberParam<Key extends KineticSumiNumericParam>(
    key: Key,
    value: KineticSumiParams[Key],
  ) {
    this.params[key] = value;
  }

  setColorParam<Key extends KineticSumiColorParam>(
    key: Key,
    value: KineticSumiParams[Key],
  ) {
    this.params[key] = value;
  }

  togglePause() {
    this.paused = !this.paused;
  }

  clear() {
    this.clearRevision += 1;
  }

  reset() {
    Object.assign(this.params, createKineticSumiParams());
    this.paused = false;
    this.clearRevision += 1;
    this.resetRevision += 1;
  }
}

export function createKineticSumiController() {
  return new KineticSumiController();
}
