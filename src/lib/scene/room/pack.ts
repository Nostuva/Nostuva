import { manifest, scene, timing } from "./pack/manifest";
import type { AmbienceTables } from "./ambience";
import type { FramingBoxes, Box as FramingBox } from "./framing";
import type { Box, CastEntry, RestStatics, RoomStatics } from "./renderer";
import { decodeBitmap, type StreamSlice } from "./stream";
import {
  manifest as afterManifest,
  scene as afterScene,
  score as afterScore,
} from "./after-pack/manifest";
import type { AfterScene, AfterScore } from "./after";

const URLS = import.meta.glob("./{pack,after-pack}/**/*.{webp,bin,json}", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>;

function url(file: string, folder = "pack"): string {
  const found = URLS[`./${folder}/${file}`];
  if (!found) throw new Error(`missing room asset ${folder}/${file}`);
  return found;
}

function box(values: readonly number[]): FramingBox {
  return { x0: values[0], y0: values[1], x1: values[2], y1: values[3] };
}

function tuple(values: readonly number[]): Box {
  return [values[0], values[1], values[2], values[3]];
}

export const ROOM = {
  arrivalFrames: manifest.arrivalFrames,
  stirFrames: manifest.stirFrames,
  cellFrames: manifest.cellFrames,
  arrivalCellFrame: timing.arrival.cat_cell_frame,
  boxes: {
    master: { w: scene.size[0], h: scene.size[1] },
    must: box(manifest.must),
    want: box(manifest.want),
    margin: manifest.margin,
    band: { y0: manifest.band[0], y1: manifest.band[1] },
  } satisfies FramingBoxes,
  anchor: {
    label: box(scene.anchor.label_box),
    number: box(scene.anchor.number_box),
    scroll: box(scene.anchor.scroll_box),
  },
};

export function smallStillUrl(
  kind: "waiting" | "resting" | "after",
): string | null {
  const folder = kind === "after" ? "after-pack" : "pack";
  return URLS[`./${folder}/stills/${kind}-small.webp`] ?? null;
}

export function stillUrl(kind: "waiting" | "resting" | "after"): string {
  return kind === "after"
    ? url("stills/after.webp", "after-pack")
    : url(`stills/${kind}.webp`);
}

async function fetched(file: string, folder = "pack"): Promise<Blob> {
  const response = await fetch(url(file, folder));
  if (!response.ok) throw new Error(`room asset ${file}: ${response.status}`);
  return response.blob();
}

async function bitmap(
  file: string,
  premultiply: boolean,
): Promise<ImageBitmap> {
  return decodeBitmap(await fetched(file), premultiply);
}

async function json<T>(file: string): Promise<T> {
  return JSON.parse(await (await fetched(file)).text()) as T;
}

interface PlateFile {
  readonly file: string;
  readonly box: readonly number[];
}

async function cropped(
  file: string,
  crop: readonly number[],
): Promise<ImageBitmap> {
  return createImageBitmap(
    await fetched(file),
    crop[0],
    crop[1],
    crop[2] - crop[0],
    crop[3] - crop[1],
    { premultiplyAlpha: "none", colorSpaceConversion: "none" },
  );
}

export async function loadStatics(): Promise<RoomStatics> {
  const decoded = new Map<string, Promise<ImageBitmap>>();
  const plate = (file: string, premultiply: boolean) => {
    const key = `${file}:${premultiply}`;
    if (!decoded.has(key)) decoded.set(key, bitmap(file, premultiply));
    return decoded.get(key)!;
  };
  const placed = async (spec: PlateFile, premultiply = true) => ({
    bitmap: await plate(spec.file, premultiply),
    box: tuple(spec.box),
  });
  const lights = await Promise.all(
    manifest.lights.map(async light => ({
      bitmap: await cropped(scene.light_gains.file, light.crop),
      box: tuple(light.box),
      pick: [light.pick[0], light.pick[1], light.pick[2]] as const,
      flicker: light.flicker,
    })),
  );
  const spriteNames = Object.keys(
    scene.sprites,
  ) as (keyof typeof scene.sprites)[];
  const [ambience, outside, veranda, branch, foreground, masks, sprites] =
    await Promise.all([
      json<AmbienceTables>("ambience.json"),
      placed(scene.outside),
      placed(scene.veranda_without_cat),
      placed(scene.branch, false),
      placed(scene.foreground),
      placed(scene.masks, false),
      Promise.all(spriteNames.map(name => bitmap(scene.sprites[name], false))),
    ]);
  return {
    takeScale: [
      scene.size[0] / scene.take_size[0],
      scene.size[1] / scene.take_size[1],
    ],
    outside,
    veranda,
    branch,
    foreground,
    masks,
    lights,
    warm: scene.light_gains.warm,
    sprites: Object.fromEntries(
      spriteNames.map((name, index) => [name, sprites[index]]),
    ),
    cell: { box: tuple(scene.cat_cell.box) },
    ambience,
    grainTint: scene.grain.tint,
    sharpen: {
      amount: scene.upscale.sharpen_amount,
      sigma: scene.upscale.sharpen_sigma,
    },
    maxCastSize: [manifest.maxCastSize[0], manifest.maxCastSize[1]],
  };
}

interface StreamFile {
  file: string;
  frames: {
    offset: number | null;
    length: number | null;
    box?: number[];
    take_box?: number[];
    plate_cat?: number;
    settle?: number;
  }[];
}

interface Streams {
  arrival_cast: StreamFile;
  rest_stir: StreamFile;
  cat_cell: StreamFile;
}

let streams: Promise<Streams> | null = null;

function streamIndex(): Promise<Streams> {
  streams ??= json<Streams>("streams.json").catch(error => {
    streams = null;
    throw error;
  });
  return streams;
}

function slices(stream: StreamFile): StreamSlice[] {
  return stream.frames.map(entry => ({
    offset: entry.offset ?? 0,
    length: entry.offset === null ? 0 : (entry.length ?? 0),
  }));
}

export interface CastFrame extends StreamSlice, CastEntry {}

export interface CastSource {
  blob: Blob;
  frames: CastFrame[];
}

export async function loadCast(): Promise<CastSource> {
  const index = await streamIndex();
  const stream = index.arrival_cast;
  const blob = await fetched(stream.file);
  const parts = slices(stream);
  return {
    blob,
    frames: stream.frames.map((entry, i) => ({
      ...parts[i],
      box: tuple(entry.box ?? [0, 0, 0, 0]),
      takeBox: tuple(entry.take_box ?? [0, 0, 0, 0]),
      plateCat: entry.plate_cat ?? 1,
      settle: entry.settle ?? 0,
    })),
  };
}

export interface RestSource extends RestStatics {
  stir: { blob: Blob; frames: StreamSlice[] };
}

export async function loadRest(): Promise<RestSource> {
  const r = scene.resting;
  const [index, picture, stillGrain] = await Promise.all([
    streamIndex(),
    bitmap(r.file, false),
    bitmap(scene.grain.still_file, false),
  ]);
  const stream = index.rest_stir;
  return {
    picture,
    takeBox: tuple(r.take_box),
    box: tuple(r.box),
    breathingBox: tuple(r.breathing_box),
    breathRise: r.breath_rise,
    breathPeriod: r.breath_period_seconds,
    stillGrain,
    stirBox: tuple(r.stir.box),
    stir: { blob: await fetched(stream.file), frames: slices(stream) },
  };
}

export interface CellSource {
  blob: Blob;
  frames: StreamSlice[];
}

export async function loadCell(): Promise<CellSource> {
  const index = await streamIndex();
  return {
    blob: await fetched(index.cat_cell.file),
    frames: slices(index.cat_cell),
  };
}

export interface AfterSource {
  scene: AfterScene;
  score: AfterScore;
  plate: ImageBitmap;
  paper: ImageBitmap;
  light: ImageBitmap;
  levels: ImageBitmap[];
  paperBox: Box;
}

export async function loadAfter(): Promise<AfterSource> {
  const image = async (file: string) =>
    decodeBitmap(await fetched(file, "after-pack"), false);
  const [plate, paper, light, ...levels] = await Promise.all([
    image(afterScene.plate),
    image(afterScene.paper_mask),
    image(afterScene.light_map),
    ...afterScene.shadow_levels.files.map(image),
  ]);
  return {
    scene: afterScene,
    score: afterScore as unknown as AfterScore,
    plate,
    paper,
    light,
    levels,
    paperBox: tuple(afterManifest.paperBox),
  };
}

const SMALL_STILLS = new Map(
  (["waiting", "resting", "after"] as const).map(kind => [
    stillUrl(kind),
    smallStillUrl(kind),
  ]),
);

export function smallStillOf(full: string | null): string | null {
  return full ? (SMALL_STILLS.get(full) ?? null) : null;
}
