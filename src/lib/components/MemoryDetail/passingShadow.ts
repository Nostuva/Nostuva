export interface PassingShadowField {
  width: number;
  height: number;
  cx: number;
  cy: number;
  reach: number;
}

export interface ShadowBlob {
  x: number;
  y: number;
  radius: number;
  soft: number;
  depth: number;
}

export interface PassingShadow {
  gain: number;
  speed: number;
  blobs: ShadowBlob[];
}

const TAU = Math.PI * 2;

function swing(seconds: number, period: number, phase = 0): number {
  return Math.sin((TAU * seconds) / period + phase);
}

function smoothstep(low: number, high: number, value: number): number {
  const t = Math.min(1, Math.max(0, (value - low) / (high - low)));
  return t * t * (3 - 2 * t);
}

export function passingShadow(
  seconds: number,
  field: PassingShadowField,
): PassingShadow {
  const radius = field.reach * 0.62;
  const travel = field.width * 0.55;
  return {
    gain: 1 + 0.14 * swing(seconds, 5.5),
    speed: 2.2,
    blobs: [
      {
        x: field.cx + travel * swing(seconds, 11.5, 0.4),
        y: field.cy + field.height * 0.34 * swing(seconds, 7.7, 1.9),
        radius,
        soft: radius * 0.55,
        depth: 0.82,
      },
      {
        x: field.cx + travel * 0.8 * swing(seconds, 16.3, 3.2),
        y: field.cy + field.height * 0.4 * swing(seconds, 9.1, 0.3),
        radius: radius * 0.7,
        soft: radius * 0.45,
        depth: 0.55,
      },
    ],
  };
}

export function shadowTransmittance(
  x: number,
  y: number,
  shade: PassingShadow,
): number {
  let transmittance = 1;
  for (const blob of shade.blobs) {
    const distance = Math.hypot(x - blob.x, y - blob.y);
    const depth =
      blob.depth *
      (1 -
        smoothstep(blob.radius - blob.soft, blob.radius + blob.soft, distance));
    transmittance *= 1 - depth;
  }
  return transmittance;
}

export function applyPassingShadow(
  light: Float32Array,
  x: number,
  y: number,
  shade?: PassingShadow,
): void {
  if (!shade) return;
  const gain = shade.gain * shadowTransmittance(x, y, shade);
  light[0] *= gain;
  light[1] *= gain;
  light[2] *= gain;
}
