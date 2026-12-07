import { ringDistance } from "./ringDistance";

export function glideRing(
  current: Float32Array,
  velocity: Float32Array,
  target: Float32Array,
  stepMs: number,
  rate: number,
): void {
  const decay = Math.exp(-rate * stepMs);
  for (let index = 0; index < current.length; index++) {
    const offset = current[index] - target[index];
    let speed = velocity[index];
    // A critically damped spring cannot cross its target while it moves toward it no faster than rate × offset.
    if (speed * offset <= 0 && Math.abs(speed) > rate * Math.abs(offset))
      speed = -rate * offset;
    const push = speed + rate * offset;
    current[index] = target[index] + (offset + push * stepMs) * decay;
    velocity[index] = (speed - rate * push * stepMs) * decay;
  }
}

export function ringSpeed(current: Float32Array, velocity: Float32Array) {
  let motion = 0;
  let energy = 0;
  for (let index = 0; index < current.length; index++) {
    motion += Math.abs(velocity[index]);
    energy += Math.abs(current[index]);
  }
  return energy > 0 ? motion / energy : 0;
}

export function glideChange(
  current: Float32Array,
  velocity: Float32Array,
  target: Float32Array,
  horizonMs: number,
) {
  return Math.max(
    ringDistance(current, target),
    ringSpeed(current, velocity) * horizonMs,
  );
}

export class LightGlide {
  readonly layers: Float32Array;
  readonly targetLayers: Float32Array;
  readonly pool = new Float32Array(3);
  readonly targetPool = new Float32Array(3);
  private readonly layerVelocity: Float32Array;
  private readonly poolVelocity = new Float32Array(3);

  constructor(size: number) {
    this.layers = new Float32Array(size);
    this.targetLayers = new Float32Array(size);
    this.layerVelocity = new Float32Array(size);
  }

  retarget(layers: Float32Array, pool: ArrayLike<number>) {
    this.targetLayers.set(layers);
    this.targetPool.set(pool);
  }

  snap() {
    this.layers.set(this.targetLayers);
    this.layerVelocity.fill(0);
    this.pool.set(this.targetPool);
    this.poolVelocity.fill(0);
  }

  change(horizonMs: number) {
    return Math.max(
      glideChange(
        this.layers,
        this.layerVelocity,
        this.targetLayers,
        horizonMs,
      ),
      glideChange(this.pool, this.poolVelocity, this.targetPool, horizonMs),
    );
  }

  step(stepMs: number, rate: number) {
    glideRing(this.layers, this.layerVelocity, this.targetLayers, stepMs, rate);
    glideRing(this.pool, this.poolVelocity, this.targetPool, stepMs, rate);
  }
}
