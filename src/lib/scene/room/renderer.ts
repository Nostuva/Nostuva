import {
  branchDegrees,
  dripSpots,
  glintSpots,
  joinSpots,
  lampFlicker,
  lanternFlicker,
  leafPoses,
  moteSpots,
  rainStreaks,
  rippleRings,
  SPOT_STRIDE,
  steamSpots,
  type SteamStrength,
  type AmbienceTables,
  type SpotBatch,
} from "./ambience";
import type { Framing } from "./framing";
import { afterMotes, breath, loopTime, shadowElements } from "./after";
import type { AfterSource } from "./pack";
import {
  AFTER_FRAGMENT,
  BLUR_FRAGMENT,
  BREATH_FRAGMENT,
  FULL_VERTEX,
  LIGHT_FRAGMENT,
  PLATE_FRAGMENT,
  PLATE_VERTEX,
  RAIN_FRAGMENT,
  RING_FRAGMENT,
  RING_VERTEX,
  SHADOW_FRAGMENT,
  SHADOW_VERTEX,
  SHARPEN_FRAGMENT,
  SPOT_FRAGMENT,
  SPOT_VERTEX,
  STIR_FRAGMENT,
  STREAK_FRAGMENT,
  STREAK_VERTEX,
  TURN_FRAGMENT,
  TURN_VERTEX,
  UPSCALE_FRAGMENT,
  VEIL_FRAGMENT,
} from "./shaders";

export type Box = readonly [x0: number, y0: number, x1: number, y1: number];

export interface RoomStatics {
  takeScale: readonly [number, number];
  outside: { bitmap: ImageBitmap; box: Box };
  veranda: { bitmap: ImageBitmap; box: Box };
  branch: { bitmap: ImageBitmap; box: Box };
  foreground: { bitmap: ImageBitmap; box: Box };
  masks: { bitmap: ImageBitmap; box: Box };
  lights: readonly LightCrop[];
  warm: readonly number[];
  sprites: Record<string, ImageBitmap>;
  cell: { box: Box };
  ambience: AmbienceTables;
  grainTint: readonly number[];
  sharpen: { amount: number; sigma: number };
  maxCastSize: readonly [number, number];
}

export type Flicker = "lantern" | "lamp";

export interface LightCrop {
  bitmap: ImageBitmap;
  box: Box;
  pick: readonly [number, number, number];
  flicker: Flicker;
}

export interface RoomVeil {
  darkness: number;
  cover: number;
}

export interface RestStatics {
  picture: ImageBitmap;
  takeBox: Box;
  box: Box;
  breathingBox: Box;
  breathRise: number;
  breathPeriod: number;
  stillGrain: ImageBitmap;
  stirBox: Box;
}

export interface CastEntry {
  box: Box;
  takeBox: Box;
  plateCat: number;
  settle: number;
  length: number;
}

export interface RoomFrameInput {
  seconds: number;
  catStrength: number;
  cell: ImageBitmap | null;
  cast: { entry: CastEntry; bitmap: ImageBitmap } | null;
  rest: { seconds: number; stir: ImageBitmap | null } | null;
  settle: number;
  castOut: number;
  thin: boolean;
  steam: SteamStrength;
  grain: boolean;
  variant: "room" | "after" | "black";
  afterSeconds: number;
  veil: RoomVeil;
}

interface AfterPack {
  source: Omit<AfterSource, "plate" | "paper" | "light" | "levels">;
  plate: WebGLTexture;
  paper: WebGLTexture;
  light: WebGLTexture;
  levels: WebGLTexture;
}

interface Program {
  program: WebGLProgram;
  uniforms: Map<string, WebGLUniformLocation | null>;
}

interface Target {
  texture: WebGLTexture;
  framebuffer: WebGLFramebuffer;
  w: number;
  h: number;
  bytes: number;
}

const MAX_SPOTS = 2048;
export const EDGE_FADE = 0.06;
const EDGE_RAMP = 3;

export function edgeFade(width: number, gap: number): number {
  return Math.min(width * EDGE_FADE, Math.max(0, gap) * EDGE_RAMP);
}
const GRAIN_SIDE = 512;

function compile(gl: WebGL2RenderingContext, type: number, source: string) {
  const shader = gl.createShader(type)!;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost())
    throw new Error(`room shader: ${gl.getShaderInfoLog(shader)}`);
  return shader;
}

function link(
  gl: WebGL2RenderingContext,
  vertex: string,
  fragment: string,
): Program {
  const program = gl.createProgram()!;
  const shaders = [
    compile(gl, gl.VERTEX_SHADER, vertex),
    compile(gl, gl.FRAGMENT_SHADER, fragment),
  ];
  for (const shader of shaders) gl.attachShader(program, shader);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost())
    throw new Error(`room program: ${gl.getProgramInfoLog(program)}`);
  for (const shader of shaders) gl.deleteShader(shader);
  return { program, uniforms: new Map() };
}

function unit(colour: readonly number[]): [number, number, number] {
  return [colour[0] / 255, colour[1] / 255, colour[2] / 255];
}

function width(box: Box): number {
  return box[2] - box[0];
}

function height(box: Box): number {
  return box[3] - box[1];
}

export function gaussWeights(sigma: number): number[] {
  const raw = Array.from({ length: 6 }, (_, k) =>
    Math.exp(-(k * k) / (2 * sigma * sigma)),
  );
  const total = raw[0] + 2 * raw.slice(1).reduce((sum, v) => sum + v, 0);
  return raw.map(value => value / total);
}

export function inverseTurn(
  degrees: number,
  centre: readonly [number, number],
  shift: readonly [number, number],
): number[] {
  const radians = (degrees * Math.PI) / 180;
  const a = Math.cos(radians);
  const b = Math.sin(radians);
  const [cx, cy] = centre;
  const tx = (1 - a) * cx - b * cy + shift[0];
  const ty = b * cx + (1 - a) * cy + shift[1];
  return [a, -b, -(a * tx - b * ty), b, a, -(b * tx + a * ty)];
}

export function roundHalfEven(value: number): number {
  const floor = Math.floor(value);
  if (value - floor !== 0.5) return Math.round(value);
  return floor % 2 === 0 ? floor : floor + 1;
}

export function grainField(side: number, seed = 7): Uint8Array {
  let state = seed >>> 0;
  function random() {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }
  const noise = new Float32Array(side * side);
  for (let i = 0; i < noise.length; i += 1) {
    const u = Math.max(random(), 1e-12);
    noise[i] = Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * random());
  }
  const sigma = 0.9;
  const taps = Math.round(4 * sigma);
  const kernel = Array.from({ length: 2 * taps + 1 }, (_, i) =>
    Math.exp(-((i - taps) ** 2) / (2 * sigma * sigma)),
  );
  const total = kernel.reduce((sum, value) => sum + value, 0);
  function blur(from: Float32Array, horizontal: boolean) {
    const out = new Float32Array(from.length);
    for (let y = 0; y < side; y += 1)
      for (let x = 0; x < side; x += 1) {
        let sum = 0;
        for (let k = -taps; k <= taps; k += 1) {
          const xx = horizontal ? (x + k + side) % side : x;
          const yy = horizontal ? y : (y + k + side) % side;
          sum += from[yy * side + xx] * kernel[k + taps];
        }
        out[y * side + x] = sum / total;
      }
    return out;
  }
  const field = blur(blur(noise, true), false);
  const mean = field.reduce((sum, value) => sum + value, 0) / field.length;
  const std = Math.sqrt(
    field.reduce((sum, value) => sum + (value - mean) ** 2, 0) / field.length,
  );
  const bytes = new Uint8Array(side * side * 4);
  for (let i = 0; i < field.length; i += 1) {
    const level = Math.max(
      0,
      Math.min(255, Math.round(128 + ((field[i] - mean) / std) * 3 * 8)),
    );
    bytes.set([level, level, level, 255], i * 4);
  }
  return bytes;
}

export class RoomRenderer {
  readonly gl: WebGL2RenderingContext;
  drawCalls = 0;
  memoryBytes = 0;
  private readonly programs: Record<string, Program>;
  private readonly textures = new Map<string, WebGLTexture>();
  private readonly spots: WebGLBuffer;
  private readonly vao: WebGLVertexArrayObject;
  private readonly floatTargets: boolean;
  private blur: number[] = [];
  private statics!: RoomStatics;
  private hasRoom = false;
  private afterPack: AfterPack | null = null;
  private masterWidth = 0;
  private alphas: Target | null = null;
  private castTargets: [Target, Target, Target] | null = null;
  private restTargets: {
    r: [Target, Target, Target];
    s1: Target;
    s2: Target;
  } | null = null;
  private rest: RestStatics | null = null;
  private castTexture: WebGLTexture | null = null;
  private lastCastBox: Box | null = null;
  private cellTexture: WebGLTexture | null = null;
  private cellShown: ImageBitmap | null = null;
  private stirTexture: WebGLTexture | null = null;
  private framing: Framing = { scale: 1, offsetX: 0, offsetY: 0 };
  private readonly plates = new Map<ImageBitmap, WebGLTexture>();
  private exact = true;
  private grainShift = [0, 0];

  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: true,
      preserveDrawingBuffer: false,
    });
    if (!gl) throw new Error("WebGL2 unavailable");
    this.gl = gl;
    this.floatTargets = !!gl.getExtension("EXT_color_buffer_float");
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    this.programs = {
      plate: link(gl, PLATE_VERTEX, PLATE_FRAGMENT),
      light: link(gl, PLATE_VERTEX, LIGHT_FRAGMENT),
      rain: link(gl, PLATE_VERTEX, RAIN_FRAGMENT),
      streak: link(gl, STREAK_VERTEX, STREAK_FRAGMENT),
      ring: link(gl, RING_VERTEX, RING_FRAGMENT),
      spot: link(gl, SPOT_VERTEX, SPOT_FRAGMENT),
      turn: link(gl, TURN_VERTEX, TURN_FRAGMENT),
      upscale: link(gl, FULL_VERTEX, UPSCALE_FRAGMENT),
      blur: link(gl, FULL_VERTEX, BLUR_FRAGMENT),
      sharpen: link(gl, FULL_VERTEX, SHARPEN_FRAGMENT),
      stir: link(gl, FULL_VERTEX, STIR_FRAGMENT),
      breath: link(gl, FULL_VERTEX, BREATH_FRAGMENT),
      veil: link(gl, FULL_VERTEX, VEIL_FRAGMENT),
      shadow: link(gl, SHADOW_VERTEX, SHADOW_FRAGMENT),
      after: link(gl, PLATE_VERTEX, AFTER_FRAGMENT),
    };
    this.spots = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.spots);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      MAX_SPOTS * SPOT_STRIDE * 4,
      gl.DYNAMIC_DRAW,
    );
    this.vao = gl.createVertexArray()!;
    this.textures.set(
      "grain",
      this.raw(grainField(GRAIN_SIDE), GRAIN_SIDE, GRAIN_SIDE),
    );
  }

  get hasAfter(): boolean {
    return !!this.afterPack;
  }

  get roomLoaded(): boolean {
    return this.hasRoom;
  }

  setRoom(statics: RoomStatics): void {
    if (this.hasRoom) return;
    this.statics = statics;
    this.hasRoom = true;
    this.masterWidth = statics.foreground.box[2];
    this.blur = gaussWeights(statics.sharpen.sigma);
    for (const bitmap of [
      statics.outside.bitmap,
      statics.veranda.bitmap,
      statics.foreground.bitmap,
      ...statics.lights.map(light => light.bitmap),
    ])
      this.plateTexture(bitmap);
    this.textures.set("branch", this.image(statics.branch.bitmap, false));
    this.textures.set("masks", this.image(statics.masks.bitmap, true));
    for (const [name, bitmap] of Object.entries(statics.sprites))
      this.textures.set(`sprite:${name}`, this.image(bitmap, false));
  }

  setAfter(source: AfterSource): void {
    if (this.afterPack) return;
    const { plate, paper, light, levels, ...rest } = source;
    this.masterWidth = source.scene.size[0];
    this.afterPack = {
      source: rest,
      plate: this.image(plate, true),
      paper: this.gray(paper),
      light: this.gray(light),
      levels: this.layers(levels),
    };
    for (const bitmap of [plate, paper, light, ...levels]) bitmap.close();
  }

  private plateTexture(bitmap: ImageBitmap): WebGLTexture {
    let texture = this.plates.get(bitmap);
    if (!texture) {
      texture = this.image(bitmap, true);
      this.plates.set(bitmap, texture);
    }
    return texture;
  }

  get isLost(): boolean {
    return this.gl.isContextLost();
  }

  readyFor(phase: string): boolean {
    return this.hasRoom && (phase === "waiting" || !!this.restTargets);
  }

  private parameters(filtered: boolean, mipmaps: boolean) {
    const gl = this.gl;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(
      gl.TEXTURE_2D,
      gl.TEXTURE_MIN_FILTER,
      !filtered ? gl.NEAREST : mipmaps ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR,
    );
    gl.texParameteri(
      gl.TEXTURE_2D,
      gl.TEXTURE_MAG_FILTER,
      filtered ? gl.LINEAR : gl.NEAREST,
    );
  }

  private image(bitmap: ImageBitmap, filtered: boolean): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    this.parameters(filtered, filtered);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    if (filtered) gl.generateMipmap(gl.TEXTURE_2D);
    this.memoryBytes +=
      bitmap.width * bitmap.height * 4 * (filtered ? 4 / 3 : 1);
    return texture;
  }

  private gray(bitmap: ImageBitmap): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    this.parameters(true, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, bitmap);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.memoryBytes += (bitmap.width * bitmap.height * 4) / 3;
    return texture;
  }

  private layers(bitmaps: ImageBitmap[]): WebGLTexture {
    const gl = this.gl;
    const { width: w, height: h } = bitmaps[0];
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, texture);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.R8, w, h, bitmaps.length);
    bitmaps.forEach((bitmap, layer) =>
      gl.texSubImage3D(
        gl.TEXTURE_2D_ARRAY,
        0,
        0,
        0,
        layer,
        w,
        h,
        1,
        gl.RED,
        gl.UNSIGNED_BYTE,
        bitmap,
      ),
    );
    this.memoryBytes += w * h * bitmaps.length;
    return texture;
  }

  private raw(bytes: Uint8Array, w: number, h: number): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    this.parameters(false, false);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      w,
      h,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      bytes,
    );
    this.memoryBytes += w * h * 4;
    return texture;
  }

  private refill(
    texture: WebGLTexture | null,
    bitmap: ImageBitmap,
  ): WebGLTexture {
    const gl = this.gl;
    const target = texture ?? gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, target);
    if (!texture) this.parameters(false, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    return target;
  }

  private target(w: number, h: number, float: boolean, mipmaps = false) {
    const gl = this.gl;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    const levels = mipmaps ? Math.floor(Math.log2(Math.max(w, h))) + 1 : 1;
    const wide = float && this.floatTargets;
    gl.texStorage2D(gl.TEXTURE_2D, levels, wide ? gl.RGBA16F : gl.RGBA8, w, h);
    this.parameters(mipmaps, mipmaps);
    const framebuffer = gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
    gl.framebufferTexture2D(
      gl.FRAMEBUFFER,
      gl.COLOR_ATTACHMENT0,
      gl.TEXTURE_2D,
      texture,
      0,
    );
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    const bytes = w * h * (wide ? 8 : 4) * (mipmaps ? 4 / 3 : 1);
    this.memoryBytes += bytes;
    return { texture, framebuffer, w, h, bytes } satisfies Target;
  }

  private dropTarget(target: Target) {
    this.gl.deleteTexture(target.texture);
    this.gl.deleteFramebuffer(target.framebuffer);
    this.memoryBytes -= target.bytes;
  }

  private uniform(program: Program, name: string) {
    if (!program.uniforms.has(name))
      program.uniforms.set(
        name,
        this.gl.getUniformLocation(program.program, name),
      );
    return program.uniforms.get(name) ?? null;
  }

  private use(name: string): Program {
    const gl = this.gl;
    const program = this.programs[name];
    const f = this.framing;
    gl.useProgram(program.program);
    gl.uniform4f(
      this.uniform(program, "uView"),
      f.scale,
      f.offsetX,
      f.offsetY,
      0,
    );
    gl.uniform2f(
      this.uniform(program, "uCanvas"),
      this.canvas.width,
      this.canvas.height,
    );
    gl.uniform1f(this.uniform(program, "uExact"), this.exact ? 1 : 0);
    return program;
  }

  private bind(
    program: Program,
    name: string,
    slot: number,
    texture: WebGLTexture,
  ) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0 + slot);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.uniform1i(this.uniform(program, name), slot);
  }

  private premultipliedBlend() {
    const gl = this.gl;
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  private straightBlend() {
    const gl = this.gl;
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFuncSeparate(
      gl.SRC_ALPHA,
      gl.ONE_MINUS_SRC_ALPHA,
      gl.ONE,
      gl.ONE_MINUS_SRC_ALPHA,
    );
  }

  private plate(
    texture: WebGLTexture,
    box: Box,
    opacity = 1,
    uv: readonly number[] = [0, 0, 1, 1],
    straight = false,
  ) {
    if (opacity <= 0) return;
    const gl = this.gl;
    const program = this.use("plate");
    this.bind(program, "uTexture", 0, texture);
    gl.uniform4f(
      this.uniform(program, "uRect"),
      box[0],
      box[1],
      width(box),
      height(box),
    );
    gl.uniform4f(this.uniform(program, "uUvRect"), uv[0], uv[1], uv[2], uv[3]);
    gl.uniform1f(this.uniform(program, "uOpacity"), opacity);
    gl.uniform1f(this.uniform(program, "uStraight"), straight ? 1 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    this.drawCalls += 1;
  }

  private feed(data: Float32Array, stride: number, layout: readonly number[]) {
    const gl = this.gl;
    const capacity = Math.floor((MAX_SPOTS * SPOT_STRIDE) / stride);
    const count = Math.min(Math.floor(data.length / stride), capacity);
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.spots);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data.subarray(0, count * stride));
    let offset = 0;
    layout.forEach((size, location) => {
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(
        location,
        size,
        gl.FLOAT,
        false,
        stride * 4,
        offset * 4,
      );
      gl.vertexAttribDivisor(location, 1);
      offset += size;
    });
    for (let location = layout.length; location < 4; location += 1)
      gl.disableVertexAttribArray(location);
    return count;
  }

  private roomColours(): readonly (readonly number[])[] {
    const a = this.statics.ambience;
    return [
      a.glints.colour,
      a.steam.colour,
      a.motes.colour,
      a.chain_drips.dash_colour,
      a.chain_drips.glint_colour,
    ];
  }

  private drawSpots(
    spots: SpotBatch,
    colours: readonly (readonly number[])[] = this.roomColours(),
  ) {
    if (spots.count === 0) return;
    const gl = this.gl;
    this.premultipliedBlend();
    const program = this.use("spot");
    gl.uniform3fv(this.uniform(program, "uColours[0]"), colours.flatMap(unit));
    const count = this.feed(spots.data, SPOT_STRIDE, [4, 4, 1]);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count);
    this.drawCalls += 1;
  }

  private scissorTo(box: Box) {
    const gl = this.gl;
    const [x0, y0, x1, y1] = box;
    const { scale, offsetX, offsetY } = this.framing;
    const left = Math.max(0, Math.floor(x0 * scale + offsetX) - 1);
    const top = Math.max(0, Math.floor(y0 * scale + offsetY) - 1);
    const right = Math.min(
      this.canvas.width,
      Math.ceil(x1 * scale + offsetX) + 1,
    );
    const bottom = Math.min(
      this.canvas.height,
      Math.ceil(y1 * scale + offsetY) + 1,
    );
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(
      left,
      this.canvas.height - bottom,
      Math.max(0, right - left),
      Math.max(0, bottom - top),
    );
  }

  private canvasTarget(): Target {
    const { width: w, height: h } = this.canvas;
    if (!this.alphas || this.alphas.w !== w || this.alphas.h !== h) {
      if (this.alphas) this.dropTarget(this.alphas);
      this.alphas = this.target(w, h, false);
    }
    return this.alphas;
  }

  private drawAlphaMaps(u: number, thin: boolean) {
    const gl = this.gl;
    const a = this.statics.ambience;
    const { width: w, height: h } = this.canvas;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.canvasTarget().framebuffer);
    gl.viewport(0, 0, w, h);
    this.scissorTo(this.statics.outside.box);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.MAX);
    const rings = rippleRings(a.ripples, u);
    if (rings.length > 0) {
      const program = this.use("ring");
      gl.uniform4f(this.uniform(program, "uChannel"), 1, 0, 0, 0);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, this.feed(rings, 4, [4]));
      this.drawCalls += 1;
    }
    const layers = [
      [a.rain_far, [0, 1, 0, 0]],
      [a.rain_near, [0, 0, 1, 0]],
    ] as const;
    for (const [table, channel] of layers) {
      const streaks = rainStreaks(table, u, thin);
      const program = this.use("streak");
      gl.uniform1f(this.uniform(program, "uSlope"), table.slope);
      gl.uniform1f(this.uniform(program, "uSteps"), table.steps);
      gl.uniform4fv(this.uniform(program, "uChannel"), channel);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, this.feed(streaks, 4, [4]));
      this.drawCalls += 1;
    }
    gl.blendEquation(gl.FUNC_ADD);
    gl.disable(gl.SCISSOR_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
  }

  private drawRain(stage: 0 | 1) {
    const gl = this.gl;
    const a = this.statics.ambience;
    const box = this.statics.outside.box;
    this.premultipliedBlend();
    const program = this.use("rain");
    this.bind(program, "uAlphas", 0, this.alphas!.texture);
    this.bind(program, "uMasks", 1, this.textures.get("masks")!);
    gl.uniform4f(
      this.uniform(program, "uRect"),
      box[0],
      box[1],
      width(box),
      height(box),
    );
    gl.uniform3f(
      this.uniform(program, "uRippleColour"),
      ...unit(a.ripples.colour),
    );
    gl.uniform3f(
      this.uniform(program, "uFarColour"),
      ...unit(a.rain_far.colour),
    );
    gl.uniform3f(
      this.uniform(program, "uNearColour"),
      ...unit(a.rain_near.colour),
    );
    gl.uniform1i(this.uniform(program, "uStage"), stage);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    this.drawCalls += 1;
  }

  private turned(
    tile: WebGLTexture,
    box: Box,
    rows: number[],
    factor: number,
    masked: boolean,
  ) {
    const gl = this.gl;
    this.premultipliedBlend();
    const program = this.use("turn");
    this.bind(program, "uTile", 0, tile);
    this.bind(program, "uMasks", 1, this.textures.get("masks")!);
    const masks = this.statics.masks.box;
    gl.uniform4f(
      this.uniform(program, "uMaskRect"),
      masks[0],
      masks[1],
      width(masks),
      height(masks),
    );
    gl.uniform1f(this.uniform(program, "uUseMask"), masked ? 1 : 0);
    const data = new Float32Array([
      ...box,
      rows[0],
      rows[1],
      rows[2],
      factor,
      rows[3],
      rows[4],
      rows[5],
      0,
    ]);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, this.feed(data, 12, [4, 4, 4]));
    this.drawCalls += 1;
  }

  private drawBranch(u: number) {
    const { branch, ambience } = this.statics;
    const [x0, y0] = branch.box;
    const anchor = ambience.branch.anchor;
    const rows = inverseTurn(
      branchDegrees(ambience, u),
      [anchor[0] - x0, anchor[1] - y0],
      [0, 0],
    );
    this.turned(this.textures.get("branch")!, branch.box, rows, 1, false);
  }

  private drawLeaves(u: number, thin: boolean) {
    for (const pose of leafPoses(this.statics.ambience, u, thin)) {
      const bitmap = this.statics.sprites[pose.sprite];
      const w = bitmap.width;
      const h = bitmap.height;
      const side = Math.ceil(Math.hypot(w, h)) + 2;
      const x0 = roundHalfEven(pose.x - side / 2);
      const y0 = roundHalfEven(pose.y - side / 2);
      const rows = inverseTurn(
        pose.angle,
        [w / 2, h / 2],
        [(side - w) / 2, (side - h) / 2],
      );
      this.turned(
        this.textures.get(`sprite:${pose.sprite}`)!,
        [x0, y0, x0 + side, y0 + side],
        rows,
        pose.visible,
        true,
      );
    }
  }

  private drawLight(light: LightCrop, amount: number) {
    if (amount === 0) return;
    const gl = this.gl;
    const { box, pick } = light;
    const warm = this.statics.warm;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.blendEquation(amount > 0 ? gl.FUNC_ADD : gl.FUNC_REVERSE_SUBTRACT);
    const program = this.use("light");
    this.bind(program, "uTexture", 0, this.plateTexture(light.bitmap));
    gl.uniform4f(
      this.uniform(program, "uRect"),
      box[0],
      box[1],
      width(box),
      height(box),
    );
    gl.uniform3f(this.uniform(program, "uPick"), ...pick);
    gl.uniform1f(this.uniform(program, "uAmount"), Math.abs(amount));
    gl.uniform3f(this.uniform(program, "uWarm"), warm[0], warm[1], warm[2]);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    gl.blendEquation(gl.FUNC_ADD);
    this.drawCalls += 1;
  }

  private drawCell(bitmap: ImageBitmap | null, strength: number) {
    if (strength <= 0) return;
    if (bitmap && bitmap !== this.cellShown) {
      this.cellTexture = this.refill(this.cellTexture, bitmap);
      this.cellShown = bitmap;
    }
    if (!this.cellTexture) return;
    this.premultipliedBlend();
    this.plate(this.cellTexture, this.statics.cell.box, strength);
  }

  private pass(
    name: string,
    into: Target,
    box: Box,
    setup: (program: Program) => void,
  ) {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, into.framebuffer);
    gl.viewport(0, 0, width(box), height(box));
    gl.disable(gl.BLEND);
    const program = this.use(name);
    gl.uniform4f(
      this.uniform(program, "uBox"),
      box[0],
      box[1],
      width(box),
      height(box),
    );
    setup(program);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    this.drawCalls += 1;
  }

  private upscaleInto(
    targets: [Target, Target, Target],
    image: WebGLTexture,
    takeBox: Box,
    box: Box,
    grain: boolean,
  ) {
    const gl = this.gl;
    const [a, b, c] = targets;
    const size = [width(box), height(box)] as const;
    const tint = this.statics.grainTint;
    this.pass("upscale", a, box, program => {
      this.bind(program, "uImage", 0, image);
      gl.uniform4f(
        this.uniform(program, "uTakeBox"),
        takeBox[0],
        takeBox[1],
        width(takeBox),
        height(takeBox),
      );
      gl.uniform2f(this.uniform(program, "uScale"), ...this.statics.takeScale);
    });
    this.pass("blur", b, box, program => {
      this.bind(program, "uSource", 0, a.texture);
      gl.uniform2i(this.uniform(program, "uSize"), ...size);
      gl.uniform1fv(this.uniform(program, "uWeights[0]"), this.blur);
    });
    this.pass("sharpen", c, box, program => {
      this.bind(program, "uUp", 0, a.texture);
      this.bind(program, "uBlurred", 1, b.texture);
      gl.uniform2i(this.uniform(program, "uSize"), ...size);
      gl.uniform1fv(this.uniform(program, "uWeights[0]"), this.blur);
      gl.uniform1f(
        this.uniform(program, "uAmount"),
        this.statics.sharpen.amount,
      );
      gl.uniform1f(this.uniform(program, "uGrain"), grain ? 1 : 0);
      gl.uniform3f(this.uniform(program, "uTint"), tint[0], tint[1], tint[2]);
      this.bind(program, "uFresh", 2, this.textures.get("grain")!);
      gl.uniform2f(
        this.uniform(program, "uFreshShift"),
        this.grainShift[0],
        this.grainShift[1],
      );
    });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
  }

  private clearOutside(target: Target, box: Box) {
    const gl = this.gl;
    const w = width(box);
    const h = height(box);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer);
    gl.viewport(0, 0, target.w, target.h);
    gl.enable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0);
    if (w < target.w) {
      gl.scissor(w, 0, target.w - w, target.h);
      gl.clear(gl.COLOR_BUFFER_BIT);
    }
    if (h < target.h) {
      gl.scissor(0, h, target.w, target.h - h);
      gl.clear(gl.COLOR_BUFFER_BIT);
    }
    gl.disable(gl.SCISSOR_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
  }

  private layer(target: Target, box: Box, opacity = 1) {
    const gl = this.gl;
    this.clearOutside(target, box);
    gl.bindTexture(gl.TEXTURE_2D, target.texture);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.straightBlend();
    this.plate(
      target.texture,
      box,
      opacity,
      [0, 0, width(box) / target.w, height(box) / target.h],
      true,
    );
  }

  private drawCast(entry: CastEntry, bitmap: ImageBitmap, grain: boolean) {
    if (!this.castTargets) {
      const [w, h] = this.statics.maxCastSize;
      this.castTargets = [
        this.target(w, h, true),
        this.target(w, h, false),
        this.target(w, h, false, true),
      ];
    }
    this.castTexture = this.refill(this.castTexture, bitmap);
    this.upscaleInto(
      this.castTargets,
      this.castTexture,
      entry.takeBox,
      entry.box,
      grain,
    );
    this.lastCastBox = entry.box;
    this.layer(this.castTargets[2], entry.box);
  }

  setRest(rest: RestStatics): void {
    if (this.restTargets || !this.hasRoom) return;
    this.rest = rest;
    const { box } = rest;
    const w = width(box);
    const h = height(box);
    const picture = this.image(rest.picture, false);
    this.textures.set("stillGrain", this.image(rest.stillGrain, false));
    const r: [Target, Target, Target] = [
      this.target(w, h, true),
      this.target(w, h, true),
      this.target(w, h, true),
    ];
    this.upscaleInto(r, picture, rest.takeBox, box, false);
    this.gl.deleteTexture(picture);
    this.restTargets = {
      r,
      s1: this.target(w, h, true),
      s2: this.target(w, h, true, true),
    };
  }

  private drawRest(
    seconds: number,
    stir: ImageBitmap | null,
    grain: boolean,
    strength = 1,
  ) {
    const rest = this.rest;
    const targets = this.restTargets;
    if (!rest || !targets) return;
    const gl = this.gl;
    const tint = this.statics.grainTint;
    if (stir) this.stirTexture = this.refill(this.stirTexture, stir);
    this.pass("stir", targets.s1, rest.box, program => {
      this.bind(program, "uRest", 0, targets.r[2].texture);
      this.bind(program, "uStir", 1, this.stirTexture ?? targets.r[2].texture);
      const s = rest.stirBox;
      gl.uniform4f(
        this.uniform(program, "uStirBox"),
        s[0] - rest.box[0],
        s[1] - rest.box[1],
        width(s),
        height(s),
      );
      gl.uniform1f(this.uniform(program, "uHasStir"), stir ? 1 : 0);
    });
    const rise =
      rest.breathRise *
      0.5 *
      (1 - Math.cos((2 * Math.PI * seconds) / rest.breathPeriod));
    this.pass("breath", targets.s2, rest.box, program => {
      this.bind(program, "uSource", 0, targets.s1.texture);
      const b = rest.breathingBox;
      gl.uniform4f(
        this.uniform(program, "uBreathBox"),
        b[0] - rest.box[0],
        b[1] - rest.box[1],
        width(b),
        height(b),
      );
      gl.uniform1f(this.uniform(program, "uRise"), rise);
      gl.uniform1f(this.uniform(program, "uGrain"), grain ? 1 : 0);
      this.bind(program, "uStill", 1, this.textures.get("stillGrain")!);
      gl.uniform3f(this.uniform(program, "uTint"), tint[0], tint[1], tint[2]);
    });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    this.layer(targets.s2, rest.box, strength);
  }

  releaseCast(): void {
    if (this.castTargets)
      for (const target of this.castTargets) this.dropTarget(target);
    this.castTargets = null;
    this.lastCastBox = null;
    if (this.castTexture) this.gl.deleteTexture(this.castTexture);
    this.castTexture = null;
  }

  draw(framing: Framing, frame: RoomFrameInput): boolean {
    const gl = this.gl;
    if (gl.isContextLost()) return false;
    this.drawCalls = 0;
    this.framing = framing;
    this.exact =
      Math.abs(framing.scale - 1) < 1e-6 &&
      Number.isInteger(framing.offsetX) &&
      Number.isInteger(framing.offsetY);
    this.grainShift = [
      Math.floor(Math.random() * GRAIN_SIDE),
      Math.floor(Math.random() * GRAIN_SIDE),
    ];
    gl.bindVertexArray(this.vao);
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 1);
    if (frame.variant === "black" || frame.veil.cover >= 1) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, this.canvas.width, this.canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT);
      return !gl.isContextLost();
    }
    if (frame.variant === "after") {
      if (!this.afterPack) return false;
      this.drawAfter(this.afterPack, frame.afterSeconds, frame.thin);
    } else {
      if (!this.hasRoom) return false;
      this.drawRoom(frame);
    }
    this.drawVeil(frame.veil);
    gl.disable(gl.BLEND);
    return !gl.isContextLost();
  }

  private drawRoom(frame: RoomFrameInput) {
    const gl = this.gl;
    const s = this.statics;
    const loop = s.ambience.loop_seconds;
    const u = ((frame.seconds % loop) + loop) % loop;
    this.drawAlphaMaps(u, frame.thin);
    gl.bindVertexArray(this.vao);
    gl.disable(gl.BLEND);
    gl.clear(gl.COLOR_BUFFER_BIT);
    const cat = frame.catStrength;
    this.plate(this.plateTexture(s.outside.bitmap), s.outside.box);
    this.premultipliedBlend();
    if (cat < 1)
      this.plate(this.plateTexture(s.veranda.bitmap), s.veranda.box, 1 - cat);
    this.drawSpots(glintSpots(s.ambience, u));
    this.drawRain(0);
    this.drawCell(frame.cell, cat);
    this.premultipliedBlend();
    this.drawBranch(u);
    this.drawRain(1);
    this.drawSpots(dripSpots(s.ambience, u));
    this.drawLeaves(u, frame.thin);
    this.premultipliedBlend();
    this.plate(this.plateTexture(s.foreground.bitmap), s.foreground.box);
    for (const light of s.lights)
      this.drawLight(
        light,
        light.flicker === "lantern" ? lanternFlicker(u) : lampFlicker(u),
      );
    if (frame.cast)
      this.drawCast(frame.cast.entry, frame.cast.bitmap, frame.grain);
    else if (frame.castOut <= 0) this.lastCastBox = null;
    if (frame.settle > 0) this.drawRest(0, null, frame.grain, frame.settle);
    if (
      !frame.cast &&
      frame.castOut > 0 &&
      this.castTargets &&
      this.lastCastBox
    )
      this.layer(this.castTargets[2], this.lastCastBox, frame.castOut);
    if (frame.rest)
      this.drawRest(frame.rest.seconds, frame.rest.stir, frame.grain);
    this.drawSpots(
      joinSpots(
        steamSpots(s.ambience, u, frame.thin, frame.steam),
        moteSpots(s.ambience, u, frame.thin),
      ),
    );
  }

  private drawAfter(pack: AfterPack, seconds: number, calm: boolean) {
    const gl = this.gl;
    const { scene, score, paperBox } = pack.source;
    const t = loopTime(score, seconds);
    const { width: w, height: h } = this.canvas;
    const coverage = this.canvasTarget();
    gl.bindFramebuffer(gl.FRAMEBUFFER, coverage.framebuffer);
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    this.scissorTo(paperBox);
    const elements = shadowElements(scene, score, t, calm).filter(
      element => element.opacity > 0,
    );
    const data = new Float32Array(elements.length * 12);
    elements.forEach(({ rect, matrix: m, softness, opacity }, i) =>
      data.set(
        [...rect, m[0], m[1], m[2], softness, m[3], m[4], m[5], opacity],
        i * 12,
      ),
    );
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.MAX);
    const shadow = this.use("shadow");
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, pack.levels);
    gl.uniform1i(this.uniform(shadow, "uLevels"), 0);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, this.feed(data, 12, [4, 4, 4]));
    this.drawCalls += 1;
    gl.blendEquation(gl.FUNC_ADD);
    gl.disable(gl.SCISSOR_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    const program = this.use("after");
    this.bind(program, "uPlate", 0, pack.plate);
    this.bind(program, "uPaper", 1, pack.paper);
    this.bind(program, "uLight", 2, pack.light);
    this.bind(program, "uCoverage", 3, coverage.texture);
    gl.uniform4f(
      this.uniform(program, "uRect"),
      0,
      0,
      scene.size[0],
      scene.size[1],
    );
    gl.uniform1f(this.uniform(program, "uBreath"), breath(score, t));
    gl.uniform1f(this.uniform(program, "uFollow"), score.light.shadow_follow);
    gl.uniform3f(
      this.uniform(program, "uTint"),
      scene.shadow_tint[0],
      scene.shadow_tint[1],
      scene.shadow_tint[2],
    );
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    this.drawCalls += 1;
    const mote = score.motes.colour;
    this.drawSpots(afterMotes(score, t, calm), [mote, mote, mote, mote, mote]);
  }

  private pictureEdges(): [number, number, number, number] {
    const width = this.masterWidth * this.framing.scale;
    const left = this.framing.offsetX;
    const right = left + width;
    return [
      left,
      right,
      edgeFade(width, left),
      edgeFade(width, this.canvas.width - right),
    ];
  }

  private drawVeil(veil: RoomVeil) {
    const edges = this.pictureEdges();
    if (veil.darkness <= 0 && veil.cover <= 0 && edges[2] <= 0 && edges[3] <= 0)
      return;
    const gl = this.gl;
    this.premultipliedBlend();
    const program = this.use("veil");
    gl.uniform1f(this.uniform(program, "uDarkness"), veil.darkness);
    gl.uniform1f(this.uniform(program, "uCover"), veil.cover);
    gl.uniform4f(this.uniform(program, "uEdges"), ...edges);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    this.drawCalls += 1;
  }

  dispose(): void {
    const gl = this.gl;
    for (const texture of this.plates.values()) gl.deleteTexture(texture);
    this.plates.clear();
    for (const texture of this.textures.values()) gl.deleteTexture(texture);
    this.textures.clear();
    const targets = [
      this.alphas,
      ...(this.castTargets ?? []),
      ...(this.restTargets
        ? [...this.restTargets.r, this.restTargets.s1, this.restTargets.s2]
        : []),
    ];
    for (const target of targets) if (target) this.dropTarget(target);
    if (this.castTexture) gl.deleteTexture(this.castTexture);
    if (this.stirTexture) gl.deleteTexture(this.stirTexture);
    if (this.cellTexture) gl.deleteTexture(this.cellTexture);
    if (this.afterPack)
      for (const texture of [
        this.afterPack.plate,
        this.afterPack.paper,
        this.afterPack.light,
        this.afterPack.levels,
      ])
        gl.deleteTexture(texture);
    this.afterPack = null;
    gl.deleteBuffer(this.spots);
    gl.deleteVertexArray(this.vao);
    for (const program of Object.values(this.programs))
      gl.deleteProgram(program.program);
    this.memoryBytes = 0;
  }
}
