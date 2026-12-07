export function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

export function fillGrain(data: Uint8ClampedArray, next: () => number) {
  for (let index = 0; index < data.length; index += 4) {
    const grain = next();
    const fleck = next() < 0.025;
    const value = fleck ? 72 + next() * 24 : 8 + 62 * grain ** 2.2;
    const scanline = Math.floor(index / 4 / 96) % 2 === 0 ? 0.86 : 1;
    const level = Math.round(value * scanline);
    data[index] = level;
    data[index + 1] = level;
    data[index + 2] = level;
    data[index + 3] = 255;
  }
}

let tile: HTMLCanvasElement | null = null;

export function grainTile(): HTMLCanvasElement {
  if (tile) return tile;
  const canvas = document.createElement("canvas");
  canvas.width = 96;
  canvas.height = 96;
  const context = canvas.getContext("2d")!;
  const image = context.createImageData(96, 96);
  fillGrain(image.data, random(0x51a7e));
  context.putImageData(image, 0, 0);
  tile = canvas;
  return canvas;
}
