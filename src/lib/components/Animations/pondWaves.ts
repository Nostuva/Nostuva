interface Wave {
  cos: number;
  sin: number;
  wavenumber: number;
  omega: number;
  weight: number;
  phase: number;
}

export interface WaveSample {
  height: number;
  slopeX: number;
  slopeY: number;
}

export interface LotusPose {
  dx: number;
  dy: number;
  rotation: number;
  scale: number;
}

const DEG = Math.PI / 180;

function wave(
  degrees: number,
  wavelength: number,
  periodMs: number,
  weight: number,
  phase: number,
): Wave {
  const angle = degrees * DEG;
  return {
    cos: Math.cos(angle),
    sin: Math.sin(angle),
    wavenumber: (Math.PI * 2) / wavelength,
    omega: (Math.PI * 2) / periodMs,
    weight,
    phase,
  };
}

const WAVES: Wave[] = [
  wave(24, 420, 9200, 0.4, 0.4),
  wave(-31, 260, 6100, 0.3, 2.1),
  wave(68, 170, 4300, 0.2, 4.3),
  wave(-8, 110, 3100, 0.1, 5.5),
];

const WEIGHT_SUM = WAVES.reduce((sum, item) => sum + item.weight, 0);

export function sampleWaves(
  x: number,
  y: number,
  now: number,
  out: WaveSample,
): WaveSample {
  let height = 0;
  let slopeX = 0;
  let slopeY = 0;
  for (const item of WAVES) {
    const angle =
      item.wavenumber * (x * item.cos + y * item.sin) -
      item.omega * now +
      item.phase;
    height += item.weight * Math.sin(angle);
    const crest = item.weight * item.wavenumber * Math.cos(angle);
    slopeX += crest * item.cos;
    slopeY += crest * item.sin;
  }
  out.height = height / WEIGHT_SUM;
  out.slopeX = slopeX / WEIGHT_SUM;
  out.slopeY = slopeY / WEIGHT_SUM;
  return out;
}

export function waveHeight(x: number, y: number, now: number): number {
  let height = 0;
  for (const item of WAVES) {
    const angle =
      item.wavenumber * (x * item.cos + y * item.sin) -
      item.omega * now +
      item.phase;
    height += item.weight * Math.sin(angle);
  }
  return height / WEIGHT_SUM;
}

const MAX_TILT = 4.5 * DEG;

export function lotusPose(
  anchorX: number,
  anchorY: number,
  radius: number,
  phases: number[],
  now: number,
  scratch: WaveSample,
  out: LotusPose,
): LotusPose {
  const field = sampleWaves(anchorX, anchorY, now, scratch);
  const driftX = Math.sin(now * 0.00029 + phases[0]);
  const driftY = Math.sin(now * 0.00023 + phases[1]);
  const bob = Math.sin(now * 0.0011 + phases[2]);
  const roll = Math.sin(now * 0.00071 + phases[3]);
  const breath = Math.sin(now * 0.00127 + phases[4]);

  out.dx = radius * 0.26 * driftX;
  out.dy = radius * (0.1 * field.height + 0.03 * bob + 0.09 * driftY);
  out.rotation = Math.max(
    -MAX_TILT,
    Math.min(MAX_TILT, field.slopeX * radius * 0.08 + roll * 1.6 * DEG),
  );
  out.scale = 1 + 0.03 * breath + 0.02 * field.height;
  return out;
}
