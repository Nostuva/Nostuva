export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface PaletteLight {
  rgb: Rgb;
  share: number;
}

export type Linear = [number, number, number];

export interface EmitterBounds {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface Emitter {
  ring: Float32Array;
  bounds: EmitterBounds;
  cornerRadius: number;
}

export const EDGE_TEXELS = 256;
export const DEFAULT_LIGHT: Rgb = { r: 191, g: 230, b: 246 };

const BAND_DEPTH = 0.07;
const SEARCH_DEPTH = 0.4;
const ALONG_TEXELS = 0.75;
const SMOOTH_TEXELS = 2;
const OPAQUE_ALPHA = 0.5;
const EMISSION_FLOOR = 0.04;
const EMISSION_GAMMA = 0.5;
const CHROMA_TRUST = 0.02;
const SATURATION = 1.2;
const SILHOUETTE_REACH = 0.9;
const DIAGONAL_CORNER = Math.SQRT2 - 1;

export function srgbToLinear(value: number): number {
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

export function linearToSrgb(value: number): number {
  const clamped = Math.min(1, Math.max(0, value));
  return clamped <= 0.0031308
    ? clamped * 12.92
    : 1.055 * clamped ** (1 / 2.4) - 0.055;
}

export function luminance(color: Linear): number {
  return color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722;
}

function rgbToLinear(color: Rgb): Linear {
  return [
    srgbToLinear(color.r / 255),
    srgbToLinear(color.g / 255),
    srgbToLinear(color.b / 255),
  ];
}

const LINEAR_LUT = Float32Array.from({ length: 256 }, (_, value) =>
  srgbToLinear(value / 255),
);

export function averageLight(palette: PaletteLight[]): Rgb {
  if (!palette.length) return DEFAULT_LIGHT;
  let r = 0;
  let g = 0;
  let b = 0;
  let total = 0;
  for (const light of palette) {
    r += light.rgb.r * light.share;
    g += light.rgb.g * light.share;
    b += light.rgb.b * light.share;
    total += light.share;
  }
  return total > 0
    ? { r: r / total, g: g / total, b: b / total }
    : DEFAULT_LIGHT;
}

function emissionOf(color: Linear, fallback: Linear): Linear {
  const brightness = luminance(color);
  const emitted =
    EMISSION_FLOOR + (1 - EMISSION_FLOOR) * brightness ** EMISSION_GAMMA;
  const trust = Math.min(1, brightness / CHROMA_TRUST);
  const fallbackBrightness = Math.max(luminance(fallback), 1e-6);
  const source = Math.max(brightness, 1e-6);
  const chromaOf = (channel: number) => {
    const blended =
      (color[channel] / source) * trust +
      (fallback[channel] / fallbackBrightness) * (1 - trust);
    return Math.max(0, 1 + (blended - 1) * SATURATION);
  };
  const saturated: Linear = [chromaOf(0), chromaOf(1), chromaOf(2)];
  const scale = emitted / Math.max(luminance(saturated), 1e-6);
  return [saturated[0] * scale, saturated[1] * scale, saturated[2] * scale];
}

function smoothRing(ring: Float32Array): Float32Array {
  const smoothed = new Float32Array(ring.length);
  const total = SMOOTH_TEXELS * 2 + 1;
  for (let texel = 0; texel < EDGE_TEXELS; texel++) {
    for (let channel = 0; channel < 3; channel++) {
      let sum = 0;
      for (let offset = -SMOOTH_TEXELS; offset <= SMOOTH_TEXELS; offset++) {
        const neighbour = (texel + offset + EDGE_TEXELS) % EDGE_TEXELS;
        sum += ring[neighbour * 3 + channel];
      }
      smoothed[texel * 3 + channel] = sum / total;
    }
  }
  return smoothed;
}

function opaqueBounds(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
): EmitterBounds {
  let x0 = width;
  let y0 = height;
  let x1 = -1;
  let y1 = -1;
  const threshold = OPAQUE_ALPHA * 255;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (pixels[(y * width + x) * 4 + 3] < threshold) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  }
  if (x1 < 0) return { x0: 0, y0: 0, x1: 1, y1: 1 };
  return {
    x0: x0 / width,
    y0: y0 / height,
    x1: (x1 + 1) / width,
    y1: (y1 + 1) / height,
  };
}

function silhouetteRadius(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  bounds: EmitterBounds,
): number {
  const left = Math.round(bounds.x0 * width);
  const top = Math.round(bounds.y0 * height);
  const right = Math.round(bounds.x1 * width) - 1;
  const bottom = Math.round(bounds.y1 * height) - 1;
  const span = Math.min(right - left, bottom - top) + 1;
  if (span < 4) return 0;
  const threshold = OPAQUE_ALPHA * 255;
  const corners = [
    [left, top, 1, 1],
    [right, top, -1, 1],
    [right, bottom, -1, -1],
    [left, bottom, 1, -1],
  ];
  let total = 0;
  for (const [cx, cy, sx, sy] of corners) {
    let step = 0;
    while (step < span * SILHOUETTE_REACH) {
      const x = cx + sx * step;
      const y = cy + sy * step;
      if (pixels[(y * width + x) * 4 + 3] >= threshold) break;
      step++;
    }
    total += step * Math.SQRT2;
  }
  const diagonal = total / corners.length;
  return Math.min(0.5, diagonal / DIAGONAL_CORNER / span);
}

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

function perimeterPoint(box: Box, distance: number) {
  const { x, y, width, height } = box;
  if (distance < width) return { x: x + distance, y, inwardX: 0, inwardY: 1 };
  if (distance < width + height) {
    return { x: x + width, y: y + distance - width, inwardX: -1, inwardY: 0 };
  }
  if (distance < 2 * width + height) {
    return {
      x: x + width - (distance - width - height),
      y: y + height,
      inwardX: 0,
      inwardY: -1,
    };
  }
  return {
    x,
    y: y + height - (distance - 2 * width - height),
    inwardX: 1,
    inwardY: 0,
  };
}

export function emitterFromPixels(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  fallback: Rgb = DEFAULT_LIGHT,
): Emitter {
  const fallbackLinear = rgbToLinear(fallback);
  const bounds = opaqueBounds(pixels, width, height);
  const box: Box = {
    x: bounds.x0 * width,
    y: bounds.y0 * height,
    width: (bounds.x1 - bounds.x0) * width,
    height: (bounds.y1 - bounds.y0) * height,
  };
  const shortSide = Math.min(box.width, box.height);
  const perimeter = 2 * (box.width + box.height);
  const bandDepth = Math.max(2, Math.round(shortSide * BAND_DEPTH));
  const searchDepth = Math.max(bandDepth, Math.round(shortSide * SEARCH_DEPTH));
  const along = Math.max(
    1,
    Math.round((perimeter / EDGE_TEXELS) * ALONG_TEXELS),
  );
  const ring = new Float32Array(EDGE_TEXELS * 3);

  for (let texel = 0; texel < EDGE_TEXELS; texel++) {
    const point = perimeterPoint(
      box,
      ((texel + 0.5) / EDGE_TEXELS) * perimeter,
    );
    let r = 0;
    let g = 0;
    let b = 0;
    let weight = 0;
    for (let inward = 0; inward < searchDepth; inward++) {
      for (let spread = -along; spread <= along; spread++) {
        const x = Math.floor(
          point.x + point.inwardX * (inward + 0.5) + point.inwardY * spread,
        );
        const y = Math.floor(
          point.y + point.inwardY * (inward + 0.5) + point.inwardX * spread,
        );
        if (x < 0 || y < 0 || x >= width || y >= height) continue;
        const offset = (y * width + x) * 4;
        const alpha = pixels[offset + 3] / 255;
        if (alpha < OPAQUE_ALPHA) continue;
        r += LINEAR_LUT[pixels[offset]] * alpha;
        g += LINEAR_LUT[pixels[offset + 1]] * alpha;
        b += LINEAR_LUT[pixels[offset + 2]] * alpha;
        weight += alpha;
      }
      if (inward + 1 >= bandDepth && weight > 0) break;
    }
    const average: Linear =
      weight > 0 ? [r / weight, g / weight, b / weight] : fallbackLinear;
    ring.set(emissionOf(average, fallbackLinear), texel * 3);
  }

  return {
    ring: smoothRing(ring),
    bounds,
    cornerRadius: silhouetteRadius(pixels, width, height, bounds),
  };
}

export function emitterFromPalette(
  palette: PaletteLight[],
  fallback: Rgb = averageLight(palette),
): Emitter {
  const fallbackLinear = rgbToLinear(fallback);
  const ring = new Float32Array(EDGE_TEXELS * 3);
  for (let texel = 0; texel < EDGE_TEXELS; texel++) {
    const around = texel / EDGE_TEXELS;
    let total = 0;
    const mix: Linear = [0, 0, 0];
    palette.forEach((light, index) => {
      const sway =
        0.55 +
        0.45 * Math.sin(Math.PI * 2 * (around * (index + 1) + index * 0.27));
      const weight = light.share * sway;
      const linear = rgbToLinear(light.rgb);
      for (let channel = 0; channel < 3; channel++) {
        mix[channel] += linear[channel] * weight;
      }
      total += weight;
    });
    const average: Linear =
      total > 0
        ? [mix[0] / total, mix[1] / total, mix[2] / total]
        : fallbackLinear;
    ring.set(emissionOf(average, fallbackLinear), texel * 3);
  }
  return {
    ring: smoothRing(ring),
    bounds: { x0: 0, y0: 0, x1: 1, y1: 1 },
    cornerRadius: 0,
  };
}

export function meanEmission(emitter: Emitter): Linear {
  const total: Linear = [0, 0, 0];
  for (let texel = 0; texel < EDGE_TEXELS; texel++) {
    for (let channel = 0; channel < 3; channel++) {
      total[channel] += emitter.ring[texel * 3 + channel];
    }
  }
  return [
    total[0] / EDGE_TEXELS,
    total[1] / EDGE_TEXELS,
    total[2] / EDGE_TEXELS,
  ];
}

export function contrastRing(ring: Float32Array, amount: number): Float32Array {
  if (amount === 1) return ring;
  let mean = 0;
  for (const value of ring) mean += value;
  mean /= ring.length;
  const out = new Float32Array(ring.length);
  for (let index = 0; index < ring.length; index++)
    out[index] = Math.max(0, mean + (ring[index] - mean) * amount);
  return out;
}
