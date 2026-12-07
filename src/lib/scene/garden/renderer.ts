import type { Framing } from "../room/framing";
import { edgeFade } from "../room/renderer";
import {
  dripsAt,
  duckRingsAt,
  lightWeight,
  mistAlpha,
  type GardenScene,
} from "./garden";
import type { DuckEntry, DuckWater } from "./pack";
import { mipLevel } from "./tier";
import bedGust from "./pack/reeds/gust.json";

import {
  BAND_VECTORS,
  FRAGMENT,
  GUST_VECTORS,
  MAX_DROPS,
  MAX_DUCK_RINGS,
  MAX_DUCKS,
  MAX_RINGS,
  VERTEX,
} from "./shader";

export interface GardenStatics {
  afternoon: ImageBitmap;
  evening: ImageBitmap;
  foliage: ImageBitmap;
  back: ImageBitmap;
  masks: ImageBitmap;
  depth: ImageBitmap;
  noise: ImageBitmap;
  mist: ImageBitmap;
  reeds: ReedLayers;
  marks: MarkLayers | null;
}

export interface ReedLayers {
  width: number;
  height: number;
  pixels: Uint8Array;
}

export function closeStatics(statics: GardenStatics): void {
  const marks = statics.marks;
  for (const image of [
    statics.afternoon,
    statics.evening,
    statics.foliage,
    statics.back,
    statics.masks,
    statics.depth,
    statics.noise,
    statics.mist,
    ...(marks
      ? [
          marks.emptyAfternoon,
          marks.emptyEvening,
          marks.fullAfternoon,
          marks.fullEvening,
          marks.masksAfternoon,
          marks.masksEvening,
        ]
      : []),
  ])
    image.close();
}

export interface MarkLayers {
  box: readonly [number, number, number, number];
  emptyAfternoon: ImageBitmap;
  emptyEvening: ImageBitmap;
  fullAfternoon: ImageBitmap;
  fullEvening: ImageBitmap;
  masksAfternoon: ImageBitmap;
  masksEvening: ImageBitmap;
}

export interface DuckImage extends Pick<
  DuckEntry,
  "box" | "line" | "height" | "contact" | "roll" | "bow"
> {
  bitmap: ImageBitmap;
}

export interface GardenDraw {
  frame: number;
  windFrame: number;
  seconds: number;
  light: number | null;
  flow: ImageBitmap;
  duckFrame: number;
  ducks: readonly DuckImage[];
  shown: readonly number[] | null;
}

export const TEXTURE_UNITS = [
  "uAfternoon",
  "uEvening",
  "uFoliage",
  "uBack",
  "uMasks",
  "uNoise",
  "uMist",
  "uFlow",
  "uDuck0",
  "uDuck1",
  "uPairA",
  "uPairE",
  "uDepth",
  "uMarksA",
  "uMarksE",
  "uReeds",
] as const;

type Unit = (typeof TEXTURE_UNITS)[number];

export interface DepthCues {
  tilt: readonly [number, number];
  windByDepth: number;
  mist: number;
  shadow: number;
  focusFar: number;
  focusNear: number;
}

export const NO_DEPTH: DepthCues = {
  tilt: [0, 0],
  windByDepth: 0,
  mist: 0,
  shadow: 0,
  focusFar: 0,
  focusNear: 0,
};

export const STONE_DEPTH = 0.5;
const LAYER_DEPTH = [0.95, 0.36, 0, 0];
const LAYER_GAIN = [1.3, 0.8, 0, 0];
const SHADOW_OFFSET = [-250, -650];

const EXACT = new Set<Unit>(["uNoise", "uMist", "uFlow"]);
const STATIC_MIPPED: readonly Unit[] = [
  "uAfternoon",
  "uEvening",
  "uFoliage",
  "uBack",
  "uPairA",
  "uPairE",
];
const DUCKS: readonly Unit[] = ["uDuck0", "uDuck1"];

function compile(gl: WebGL2RenderingContext, type: number, source: string) {
  const shader = gl.createShader(type)!;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost())
    throw new Error(`garden shader: ${gl.getShaderInfoLog(shader)}`);
  return shader;
}

export class GardenRenderer {
  readonly gl: WebGL2RenderingContext;
  private readonly program: WebGLProgram;
  private readonly uniforms = new Map<string, WebGLUniformLocation | null>();
  private readonly textures = new Map<Unit, WebGLTexture>();
  private readonly uploaded = new Map<Unit, ImageBitmap>();
  private framing: Framing = { scale: 1, offsetX: 0, offsetY: 0 };
  private veil = [0, 0];
  private lod = 0;
  private staticMips = false;
  private readonly duckMips = new Set<Unit>();
  private readonly textureBytes = new Map<Unit, number>();

  get memoryBytes(): number {
    let total = 0;
    for (const bytes of this.textureBytes.values()) total += bytes;
    return total;
  }
  private hasMarks = false;

  constructor(
    readonly canvas: HTMLCanvasElement,
    private readonly scene: GardenScene,
    statics: GardenStatics,
    private readonly water: DuckWater,
  ) {
    const gl = canvas.getContext("webgl2", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
    });
    if (!gl) throw new Error("WebGL2 unavailable");
    this.gl = gl;
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    const program = gl.createProgram()!;
    const shaders = [
      compile(gl, gl.VERTEX_SHADER, VERTEX),
      compile(gl, gl.FRAGMENT_SHADER, FRAGMENT),
    ];
    for (const shader of shaders) gl.attachShader(program, shader);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost())
      throw new Error(`garden program: ${gl.getProgramInfoLog(program)}`);
    for (const shader of shaders) gl.deleteShader(shader);
    this.program = program;
    gl.useProgram(program);
    TEXTURE_UNITS.forEach((name, index) => {
      gl.uniform1i(this.location(name), index);
      this.textures.set(name, gl.createTexture()!);
    });
    this.upload("uAfternoon", statics.afternoon);
    this.upload("uEvening", statics.evening);
    this.upload("uFoliage", statics.foliage);
    this.upload("uBack", statics.back);
    this.upload("uMasks", statics.masks);
    this.upload("uDepth", statics.depth);
    this.upload("uNoise", statics.noise);
    this.upload("uMist", statics.mist);
    this.uploadReeds(statics.reeds);
    this.hasMarks = !!statics.marks;
    if (statics.marks) {
      const m = statics.marks;
      this.uploadPair("uPairA", m.emptyAfternoon, m.fullAfternoon);
      this.uploadPair("uPairE", m.emptyEvening, m.fullEvening);
      this.upload("uMarksA", m.masksAfternoon);
      this.upload("uMarksE", m.masksEvening);
      gl.uniform4i(
        this.location("uMarksBox"),
        m.box[0],
        m.box[1],
        m.box[2],
        m.box[3],
      );
    }
    this.uploadTables();
    this.setConstants();
    this.setDepth(NO_DEPTH);
  }

  private location(name: string): WebGLUniformLocation | null {
    if (!this.uniforms.has(name))
      this.uniforms.set(name, this.gl.getUniformLocation(this.program, name));
    return this.uniforms.get(name) ?? null;
  }

  private bind(unit: Unit): void {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0 + TEXTURE_UNITS.indexOf(unit));
    gl.bindTexture(gl.TEXTURE_2D, this.textures.get(unit)!);
  }

  private upload(unit: Unit, bitmap: ImageBitmap): void {
    if (this.uploaded.get(unit) === bitmap) return;
    const gl = this.gl;
    this.bind(unit);
    const filter = EXACT.has(unit) ? gl.NEAREST : gl.LINEAR;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      bitmap,
    );
    this.textureBytes.set(unit, bitmap.width * bitmap.height * 4);
    this.uploaded.set(unit, bitmap);
    this.duckMips.delete(unit);
    if (this.lod > 0 && DUCKS.includes(unit)) this.mip(unit);
  }

  private uploadReeds({ width, height, pixels }: ReedLayers): void {
    const gl = this.gl;
    this.bind("uReeds");
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      width,
      height,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      pixels,
    );
    this.textureBytes.set("uReeds", pixels.byteLength);
  }

  private uploadPair(unit: Unit, left: ImageBitmap, right: ImageBitmap): void {
    const gl = this.gl;
    this.bind(unit);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const { width, height } = left;
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      width * 2,
      height,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      null,
    );
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, left);
    gl.texSubImage2D(
      gl.TEXTURE_2D,
      0,
      width,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      right,
    );
    this.textureBytes.set(unit, width * 2 * height * 4);
  }

  setDepth(cues: DepthCues): void {
    const gl = this.gl;
    gl.useProgram(this.program);
    gl.uniform2f(this.location("uTilt"), cues.tilt[0], cues.tilt[1]);
    gl.uniform4f(
      this.location("uCues"),
      cues.windByDepth,
      cues.mist,
      cues.shadow,
      cues.focusFar,
    );
    gl.uniform1f(this.location("uFocusNear"), cues.focusNear);
    gl.uniform4fv(this.location("uLayerDepth"), LAYER_DEPTH);
    gl.uniform4fv(this.location("uLayerGain"), LAYER_GAIN);
    gl.uniform2fv(this.location("uShadowOffset"), SHADOW_OFFSET);
  }

  private uploadTables(): void {
    const { gust } = this.scene.wind;
    const band = this.scene.mist_band;
    if (gust.length > GUST_VECTORS * 4 || band.length > BAND_VECTORS * 4)
      throw new Error("garden tables longer than the shader's uniform arrays");
    const packed = (values: readonly number[], vectors: number) => {
      const data = new Float32Array(vectors * 4);
      data.set(values);
      return data;
    };
    this.gl.uniform4fv(this.location("uGust"), packed(gust, GUST_VECTORS));
    this.gl.uniform4fv(this.location("uBand"), packed(band, BAND_VECTORS));
  }

  private setConstants(): void {
    const gl = this.gl;
    const { scene } = this;
    const water = scene.water;
    gl.uniform1i(this.location("uGustCount"), scene.wind.gust.length);
    gl.uniform1f(this.location("uFps"), scene.fps);
    gl.uniform1f(this.location("uFlowStep"), scene.wind.flow_step_px);
    gl.uniform1f(this.location("uNoiseRange"), scene.noise_range);
    gl.uniform1i(this.location("uMistTop"), scene.mist_top);
    gl.uniform3fv(this.location("uMistColour"), water.mist_colour);
    gl.uniform4f(
      this.location("uWater"),
      water.calm_shimmer,
      water.gust_gain,
      water.gust_speed,
      water.gust_sparkle,
    );
    gl.uniform3f(
      this.location("uRingGain"),
      water.ring_push,
      water.ring_light,
      0,
    );
    const { ring, reflect, contact } = this.water;
    gl.uniform4f(
      this.location("uDuckRingShape"),
      ring.sigma,
      ring.trough,
      ring.push,
      ring.wobble,
    );
    gl.uniform3f(
      this.location("uDuckRingLight"),
      ring.lift,
      ring.breakup,
      this.water.open_from,
    );
    gl.uniform3f(
      this.location("uReflect"),
      reflect.alpha,
      reflect.dark,
      reflect.reach,
    );
    gl.uniform4f(
      this.location("uContact"),
      contact.dark,
      contact.fall,
      contact.reach,
      contact.edge,
    );
  }

  setFraming(framing: Framing): void {
    this.framing = framing;
    this.lod = mipLevel(framing.scale);
    if (this.lod === 0) return;
    if (!this.staticMips) {
      this.staticMips = true;
      for (const unit of STATIC_MIPPED)
        if (this.textureBytes.has(unit)) this.mip(unit);
    }
    for (const unit of DUCKS)
      if (this.uploaded.has(unit) && !this.duckMips.has(unit)) this.mip(unit);
  }

  private mip(unit: Unit): void {
    const gl = this.gl;
    this.bind(unit);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(
      gl.TEXTURE_2D,
      gl.TEXTURE_MIN_FILTER,
      gl.LINEAR_MIPMAP_LINEAR,
    );
    const bytes = this.textureBytes.get(unit) ?? 0;
    this.textureBytes.set(unit, Math.round((bytes * 4) / 3));
    if (DUCKS.includes(unit)) this.duckMips.add(unit);
  }

  setVeil(darkness: number, cover: number): void {
    this.veil = [darkness, cover];
  }

  draw(state: GardenDraw, over = 1): boolean {
    const gl = this.gl;
    const { scene } = this;
    if (gl.isContextLost()) return false;
    gl.useProgram(this.program);
    if (over < 1) {
      gl.enable(gl.BLEND);
      gl.blendColor(0, 0, 0, over);
      gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
    } else gl.disable(gl.BLEND);
    const w = lightWeight(scene, state.seconds, state.light);
    this.upload("uFlow", state.flow);
    for (const [index, duck] of state.ducks.slice(0, MAX_DUCKS).entries())
      this.upload(index === 0 ? "uDuck0" : "uDuck1", duck.bitmap);
    for (const unit of TEXTURE_UNITS) this.bind(unit);

    const { scale, offsetX, offsetY } = this.framing;
    const width = scene.master[0] * scale;
    gl.uniform4f(
      this.location("uFraming"),
      scale,
      offsetX,
      offsetY,
      this.canvas.width,
    );
    gl.uniform2f(this.location("uVeil"), this.veil[0], this.veil[1]);
    gl.uniform1f(this.location("uCanvasHeight"), this.canvas.height);
    gl.uniform2f(
      this.location("uEdges"),
      edgeFade(width, offsetX),
      edgeFade(width, this.canvas.width - offsetX - width),
    );
    gl.uniform1f(this.location("uW"), w);
    gl.uniform1f(this.location("uLod"), this.lod);
    const marksOn = this.hasMarks && !!state.shown;
    gl.uniform1i(this.location("uMarksOn"), marksOn ? 1 : 0);
    if (marksOn) gl.uniform1fv(this.location("uShown"), state.shown!);
    gl.uniform1f(this.location("uSeconds"), state.seconds);
    gl.uniform1f(
      this.location("uMistAlpha"),
      mistAlpha(scene, state.seconds, state.light),
    );
    gl.uniform1i(
      this.location("uMistShift"),
      Math.floor(state.seconds * scene.water.mist_speed) % 3840,
    );

    const { rings, drops } = dripsAt(scene, state.seconds, state.light);
    const ringData = new Float32Array(MAX_RINGS * 4);
    rings
      .slice(0, MAX_RINGS)
      .forEach((ring, i) =>
        ringData.set([ring.x, ring.surface, ring.radius, ring.fade], i * 4),
      );
    gl.uniform4fv(this.location("uRings"), ringData);
    gl.uniform1i(
      this.location("uRingCount"),
      Math.min(rings.length, MAX_RINGS),
    );
    const dropData = new Float32Array(MAX_DROPS * 3);
    drops
      .slice(0, MAX_DROPS)
      .forEach((drop, i) => dropData.set([drop.x, drop.y, drop.speed], i * 3));
    gl.uniform3fv(this.location("uDrops"), dropData);
    gl.uniform1i(
      this.location("uDropCount"),
      Math.min(drops.length, MAX_DROPS),
    );
    const duckData = new Float32Array(MAX_DUCKS * 4);
    state.ducks
      .slice(0, MAX_DUCKS)
      .forEach((duck, i) => duckData.set(duck.box, i * 4));
    gl.uniform4fv(this.location("uDuckBox"), duckData);
    const waterData = new Float32Array(MAX_DUCKS * 4);
    const liftData = new Float32Array(MAX_DUCKS);
    const rollData = new Float32Array(MAX_DUCKS);
    state.ducks.slice(0, MAX_DUCKS).forEach((duck, i) => {
      waterData.set(
        [duck.line, duck.height, duck.contact.x, duck.contact.half],
        i * 4,
      );
      liftData[i] = duck.contact.lift;
      rollData[i] = duck.roll ?? 0;
    });
    gl.uniform4fv(this.location("uDuckWater"), waterData);
    gl.uniform1fv(this.location("uDuckLift"), liftData);
    gl.uniform1fv(this.location("uDuckRoll"), rollData);
    const bows = state.ducks.flatMap(({ bow }) => {
      if (!bow || Math.abs(bow[4]) < 0.02) return [];
      const [x, y, a, b, direction] = bow;
      return [
        {
          x,
          y,
          a,
          b,
          strength: 0.75 * Math.abs(direction),
          direction: Math.sign(direction),
        },
      ];
    });
    const duckRings = [
      ...bows,
      ...duckRingsAt(scene, this.water, state.duckFrame),
    ].slice(0, MAX_DUCK_RINGS);
    const bowDirections = new Float32Array(MAX_DUCK_RINGS);
    bows.forEach((bow, i) => (bowDirections[i] = bow.direction));
    gl.uniform4fv(this.location("uBowDirections"), bowDirections);
    const duckRingData = new Float32Array(MAX_DUCK_RINGS * 4);
    const duckRingStrength = new Float32Array(MAX_DUCK_RINGS);
    duckRings.forEach((ring, i) => {
      duckRingData.set([ring.x, ring.y, ring.a, ring.b], i * 4);
      duckRingStrength[i] = ring.strength;
    });
    gl.uniform4fv(this.location("uDuckRings"), duckRingData);
    gl.uniform4fv(this.location("uDuckRingStrength"), duckRingStrength);
    gl.uniform1i(this.location("uDuckRingCount"), duckRings.length);
    const gust = (lag: number) =>
      bedGust[(state.windFrame - lag + bedGust.length) % bedGust.length];
    gl.uniform4fv(this.location("uBedGust"), [...gust(0), ...gust(5)]);
    gl.uniform2fv(this.location("uBedEarlier"), gust(12));
    gl.uniform1i(
      this.location("uDuckCount"),
      Math.min(state.ducks.length, MAX_DUCKS),
    );

    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    return true;
  }

  dispose(): void {
    const gl = this.gl;
    for (const texture of this.textures.values()) gl.deleteTexture(texture);
    gl.deleteProgram(this.program);
    this.textures.clear();
    this.uploaded.clear();
  }
}
