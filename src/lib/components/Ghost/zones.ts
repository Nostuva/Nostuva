import type { Rect } from "../Field/types";

export interface GhostZone extends Rect {
  feather: number;
}

export interface ZoneSprite {
  canvas: HTMLCanvasElement;
  x: number;
  y: number;
  width: number;
  height: number;
}

const ZONE_CORNER = 18;
function smooth(value: number) {
  const clamped = Math.min(1, Math.max(0, value));
  return clamped * clamped * (3 - 2 * clamped);
}

const ALPHA_STEPS = 512;

function packed(
  colour: readonly [number, number, number],
  alpha: number,
): number {
  return (
    ((Math.round(alpha * 255) << 24) |
      (colour[2] << 16) |
      (colour[1] << 8) |
      colour[0]) >>>
    0
  );
}

// One alpha per pixel in a single write: stacking many low-alpha fills of a near-black colour loses colour to 8-bit premultiplied rounding and draws dark rings round the zone.
export function drawFeathered(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  feather: number,
  ratio: number,
  colour: readonly [number, number, number] = [0, 0, 0],
) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const image = context.createImageData(canvas.width, canvas.height);
  const pixels = new Uint32Array(image.data.buffer);
  const halfWidth = width / 2;
  const halfHeight = height / 2;
  const corner = Math.min(ZONE_CORNER, halfWidth, halfHeight);
  const straightX = halfWidth - corner;
  const straightY = halfHeight - corner;
  const solid = packed(colour, 1);
  const table = Uint32Array.from({ length: ALPHA_STEPS }, (_, step) =>
    packed(colour, 1 - smooth(step / (ALPHA_STEPS - 1))),
  );
  const scale = (ALPHA_STEPS - 1) / feather;
  const reachX = Float64Array.from(
    { length: image.width },
    (_, column) =>
      Math.abs((column + 0.5) / ratio - feather - halfWidth) - straightX,
  );
  const firstStraight = reachX.findIndex(reach => reach <= 0);
  const straightFrom = firstStraight < 0 ? image.width : firstStraight;
  const straightTo =
    firstStraight < 0
      ? image.width
      : reachX.findLastIndex(reach => reach <= 0) + 1;
  function pixelFor(outside: number): number {
    if (outside <= 0) return solid;
    return outside < feather ? table[(outside * scale) | 0] : 0;
  }
  let bandRow = -1;
  for (let row = 0; row < image.height; row++) {
    const reachY =
      Math.abs((row + 0.5) / ratio - feather - halfHeight) - straightY;
    const base = row * image.width;
    if (reachY <= 0 && bandRow >= 0) {
      pixels.copyWithin(base, bandRow, bandRow + image.width);
      continue;
    }
    if (reachY <= 0) bandRow = base;
    pixels.fill(
      pixelFor(reachY - corner),
      base + straightFrom,
      base + straightTo,
    );
    for (let column = 0; column < image.width; column++) {
      if (column === straightFrom) column = Math.max(column, straightTo);
      if (column >= image.width) break;
      const dx = reachX[column];
      const outside =
        reachY <= 0 ? dx - corner : Math.hypot(dx, reachY) - corner;
      pixels[base + column] = pixelFor(outside);
    }
  }
  context.putImageData(image, 0, 0);
}

export function createZoneSprites(
  ratio: number,
  colour: readonly [number, number, number] = [0, 0, 0],
) {
  const canvases = new Map<string, HTMLCanvasElement>();

  return function spriteFor(zone: GhostZone): ZoneSprite {
    const width = Math.max(1, Math.round(zone.w));
    const height = Math.max(1, Math.round(zone.h));
    const key = `${width}x${height}x${zone.feather}`;
    const logicalWidth = width + zone.feather * 2;
    const logicalHeight = height + zone.feather * 2;
    let canvas = canvases.get(key);
    if (!canvas) {
      canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(logicalWidth * ratio));
      canvas.height = Math.max(1, Math.round(logicalHeight * ratio));
      drawFeathered(canvas, width, height, zone.feather, ratio, colour);
      canvases.set(key, canvas);
    }
    return {
      canvas,
      x: zone.x - zone.feather,
      y: zone.y - zone.feather,
      width: logicalWidth,
      height: logicalHeight,
    };
  };
}
