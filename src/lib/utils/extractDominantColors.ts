import type { MemoryColor } from "$types";

/**
 * Best-effort client-side dominant color extraction, used only as a fallback
 * when the stored `memory_colors` palette is not yet available (e.g. before the
 * enrichment pipeline has run for a freshly added image).
 *
 * Downscales the already-loaded image to a tiny offscreen canvas, buckets the
 * pixels into a coarse color cube, and returns the heaviest buckets as
 * `{ hex, weight }`. Returns `[]` if pixel data can't be read (e.g. a tainted
 * canvas), so callers can simply fall back to no glow.
 */
export function extractDominantColors(
  img: HTMLImageElement,
  maxColors = 5,
): MemoryColor[] {
  try {
    const sample = 48;
    const canvas = document.createElement("canvas");
    canvas.width = sample;
    canvas.height = sample;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return [];

    ctx.drawImage(img, 0, 0, sample, sample);
    const { data } = ctx.getImageData(0, 0, sample, sample);

    // Quantize to a 5-bit-per-channel cube (32 levels) and accumulate.
    const buckets = new Map<
      number,
      { r: number; g: number; b: number; n: number }
    >();
    let total = 0;

    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3];
      if (a < 16) continue;
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];

      // Skip near-black / near-white so the glow keeps actual hues.
      const max = Math.max(r, g, b);
      const min = Math.min(r, g, b);
      if (max < 24 || min > 236) continue;

      const key = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
      const bucket = buckets.get(key);
      if (bucket) {
        bucket.r += r;
        bucket.g += g;
        bucket.b += b;
        bucket.n += 1;
      } else {
        buckets.set(key, { r, g, b, n: 1 });
      }
      total += 1;
    }

    if (total === 0) return [];

    return [...buckets.values()]
      .sort((a, b) => b.n - a.n)
      .slice(0, maxColors)
      .map(({ r, g, b, n }) => ({
        hex: rgbToHex(Math.round(r / n), Math.round(g / n), Math.round(b / n)),
        weight: n / total,
      }));
  } catch {
    return [];
  }
}

function rgbToHex(r: number, g: number, b: number): string {
  return `#${((1 << 24) | (r << 16) | (g << 8) | b).toString(16).slice(1)}`;
}
