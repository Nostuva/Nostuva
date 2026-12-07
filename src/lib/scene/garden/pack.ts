import { framing, marks, scene } from "./pack/manifest";
import type { Box, FramingBoxes } from "$lib/scene/room/framing";
import { decodeBitmap, type StreamSlice } from "$lib/scene/room/stream";
import type { DuckClip, GardenScene } from "./garden";
import type { GardenStatics, ReedLayers } from "./renderer";

const URLS = import.meta.glob("./pack/**/*.{webp,bin,json}", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>;

function url(file: string): string {
  const found = URLS[`./pack/${file}`];
  if (!found) throw new Error(`missing garden asset ${file}`);
  return found;
}

function box(values: readonly number[]): Box {
  return { x0: values[0], y0: values[1], x1: values[2], y1: values[3] };
}

export const GARDEN = {
  scene: scene as unknown as GardenScene,
  boxes: {
    master: { w: scene.master[0], h: scene.master[1] },
    must: box(framing.must),
    want: box(framing.want),
    margin: framing.must_margin,
    band: {
      y0: framing.must[1] - framing.must_margin,
      y1: framing.want[3],
    },
  } satisfies FramingBoxes,
  stone: box(framing.stone_face),
  number: framing.number,
  label: framing.label,
  marksBox: marks.box,
  inkPixel: -framing.ink.shade.offset[0],
};

export function smallGardenStillUrl(
  kind: "waiting" | "resting",
): string | null {
  return URLS[`./pack/stills/${kind}-small.webp`] ?? null;
}

export function gardenStillUrl(kind: "waiting" | "resting"): string {
  return url(`stills/${kind}.webp`);
}

async function fetched(file: string): Promise<Blob> {
  const response = await fetch(url(file));
  if (!response.ok) throw new Error(`garden asset ${file}: ${response.status}`);
  return response.blob();
}

async function bitmap(file: string): Promise<ImageBitmap> {
  return decodeBitmap(await fetched(file), false);
}

const REED_SIZE = [2688, 3312] as const;

// Raw RGBA, not an image: the RGB channels are signed paint offsets under alpha 0, which a decoder that premultiplies would erase.
async function reedLayers(): Promise<ReedLayers> {
  // ponytail: WebKit before Safari 16.4 lacks DecompressionStream; its reeds stay still (all alpha 0) rather than the garden falling back to a still.
  if (typeof DecompressionStream === "undefined")
    return { width: 1, height: 1, pixels: new Uint8Array(4) };
  const inflated = (await fetched("reeds/layers.bin"))
    .stream()
    .pipeThrough(new DecompressionStream("gzip"));
  const pixels = new Uint8Array(await new Response(inflated).arrayBuffer());
  const [width, height] = REED_SIZE;
  if (pixels.byteLength !== width * height * 4)
    throw new Error(`garden reed layers: ${pixels.byteLength} bytes`);
  return { width, height, pixels };
}

const MARK_FILES = ["empty", "full", "masks"].flatMap(kind =>
  ["afternoon", "evening"].map(light => `marks/${kind}-${light}.webp`),
);

let markPixels: Promise<ImageData[]> | null = null;

export function loadMarkPixels(): Promise<ImageData[]> {
  markPixels ??= decodeMarkPixels().catch(error => {
    markPixels = null;
    throw error;
  });
  return markPixels;
}

async function decodeMarkPixels(): Promise<ImageData[]> {
  const [w, h] = [marks.box[2] - marks.box[0], marks.box[3] - marks.box[1]];
  return Promise.all(
    MARK_FILES.map(async file => {
      const image = await bitmap(file);
      const canvas = new OffscreenCanvas(w, h);
      const context = canvas.getContext("2d", { colorSpace: "srgb" })!;
      context.drawImage(image, 0, 0);
      image.close();
      return context.getImageData(0, 0, w, h);
    }),
  );
}

export async function loadGardenStatics(): Promise<GardenStatics> {
  const [reedsLoad, ...settled] = await Promise.allSettled([
    reedLayers(),
    ...[
      "plates/afternoon.webp",
      "plates/evening.webp",
      "foliage/foliage.webp",
      "foliage/back.webp",
      "masks/scene-masks.webp",
      "depth/depth.webp",
      "water/noise.webp",
      "water/mist.webp",
      ...MARK_FILES,
    ].map(bitmap),
  ]);
  const images = (settled as PromiseSettledResult<ImageBitmap>[]).flatMap(r =>
    r.status === "fulfilled" ? [r.value] : [],
  );
  const failure = [reedsLoad, ...settled].find(r => r.status === "rejected");
  if (failure) {
    for (const image of images) image.close();
    throw (failure as PromiseRejectedResult).reason;
  }
  const reeds = (reedsLoad as PromiseFulfilledResult<ReedLayers>).value;
  const [
    afternoon,
    evening,
    foliage,
    back,
    masks,
    depth,
    noise,
    mist,
    ...layers
  ] = images;
  return {
    afternoon,
    evening,
    foliage,
    back,
    masks,
    depth,
    noise,
    mist,
    reeds,
    marks: {
      box: marks.box,
      emptyAfternoon: layers[0],
      emptyEvening: layers[1],
      fullAfternoon: layers[2],
      fullEvening: layers[3],
      masksAfternoon: layers[4],
      masksEvening: layers[5],
    },
  };
}

export interface DuckEntry extends StreamSlice {
  clip: DuckClip;
  frame: number;
  duck: string;
  box: [number, number, number, number];
  line: number;
  height: number;
  contact: { x: number; half: number; lift: number };
  roll?: number;
  bow?: [number, number, number, number, number];
}

export interface DuckRingBirth {
  t: number;
  x: number;
  y: number;
  half: number;
  depth: number;
  amp: number;
}

export interface DuckWater {
  rings: Record<
    string,
    { arrival: DuckRingBirth[]; sleep: DuckRingBirth[]; sleep_period: number }
  >;
  ring: {
    speed: number;
    life: number;
    rise: number;
    sigma: number;
    trough: number;
    lift: number;
    push: number;
    wobble: number;
    breakup: number;
  };
  reflect: { alpha: number; dark: number; reach: number };
  contact: { dark: number; fall: number; reach: number; edge: number };
  open_from: number;
}

export interface GardenStreams {
  flow: { blob: Blob; slices: StreamSlice[] };
  ducks: { blob: Blob; entries: DuckEntry[]; water: DuckWater };
}

function byFrame<T extends StreamSlice & { frame: number }>(entries: T[]): T[] {
  return [...entries].sort((a, b) => a.frame - b.frame);
}

export async function loadGardenStreams(
  withDucks: boolean,
): Promise<GardenStreams> {
  const index = JSON.parse(await (await fetched("streams.json")).text());
  const [flow, ducks] = await Promise.all([
    fetched("wind-flow.bin"),
    withDucks ? fetched("ducks.bin") : Promise.resolve(new Blob()),
  ]);
  return {
    flow: { blob: flow, slices: byFrame(index["wind-flow"]) },
    ducks: {
      blob: ducks,
      entries: withDucks ? index.ducks : [],
      water: index.duck_water,
    },
  };
}

const SMALL_GARDEN_STILLS = new Map(
  (["waiting", "resting"] as const).map(kind => [
    gardenStillUrl(kind),
    smallGardenStillUrl(kind),
  ]),
);

export function smallGardenStillOf(full: string | null): string | null {
  return full ? (SMALL_GARDEN_STILLS.get(full) ?? null) : null;
}
