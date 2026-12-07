import { EDGE_TEXELS } from "./edgeColors";
import type { PassingShadow } from "./passingShadow";
import {
  createModulation,
  fillModulation,
  GUARD_FEATHER,
  GUARD_PAD,
  INTERIOR_MARGIN,
  LOBE_COUNT,
  LOBES,
  MAX_GUARDS,
  MOD_TEXELS,
  renderRadiance,
  RING_RANGE,
  STATIC_TIME,
  DITHER_GATE,
  type RadianceScene,
} from "./radianceModel";

export interface Radiance {
  readonly minFrameMs: number;
  setScene(scene: RadianceScene): void;
  draw(seconds: number, still: boolean, shade?: PassingShadow): void;
  dispose(): void;
}

const GL_SCALE = 0.3;
const CANVAS_SCALE = 0.08;
const CANVAS_FRAME_MS = 50;
const MAX_SHADOW_BLOBS = 2;

const VERTEX_SOURCE = `
attribute vec2 aPosition;
void main() {
  gl_Position = vec4(aPosition, 0.0, 1.0);
}
`;

const FRAGMENT_SOURCE = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

#define GUARDS ${MAX_GUARDS}

uniform vec2 uResolution;
uniform float uScale;
uniform vec4 uRect;
uniform float uRadius;
uniform float uPerimeter;
uniform vec4 uScales;
uniform vec4 uWeights;
uniform vec4 uBreathing;
uniform vec4 uPool;
uniform vec2 uPoolShape;
uniform vec4 uGuards[GUARDS];
uniform float uCaps[GUARDS];
uniform sampler2D uRings;
uniform sampler2D uMod;
uniform float uShadowGain;
uniform vec4 uShadowBlobs[${MAX_SHADOW_BLOBS}];
uniform float uShadowDepth[${MAX_SHADOW_BLOBS}];

float shadowTransmittance(vec2 css) {
  float transmittance = 1.0;
  for (int i = 0; i < ${MAX_SHADOW_BLOBS}; i++) {
    vec4 blob = uShadowBlobs[i];
    if (uShadowDepth[i] <= 0.0) continue;
    float distance = length(css - blob.xy);
    float shade = uShadowDepth[i] * (1.0 - smoothstep(blob.z - blob.w, blob.z + blob.w, distance));
    transmittance *= 1.0 - shade;
  }
  return transmittance;
}

const float QUARTER = 1.5707963;
const float MARGIN = ${INTERIOR_MARGIN.toFixed(1)};
const float RING_RANGE = ${RING_RANGE.toFixed(1)};
const float LOGISTIC = 1.702;
const float GUARD_PAD = ${GUARD_PAD.toFixed(1)};
const float GUARD_FEATHER = ${GUARD_FEATHER.toFixed(1)};
const float DITHER_GATE = ${DITHER_GATE.toFixed(1)};

vec3 encode(vec3 c) {
  c = clamp(c, 0.0, 1.0);
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
}

float roundedDistance(vec2 q, vec2 halfSize, float radius) {
  vec2 e = abs(q) - (halfSize - radius);
  return length(max(e, 0.0)) + min(max(e.x, e.y), 0.0) - radius;
}

float perimeterParam(vec2 q, vec2 halfSize) {
  float width = uRect.z;
  float height = uRect.w;
  vec2 inner = halfSize - uRadius;
  vec2 a = abs(q);
  float arc = uRadius * 2.0;
  float travelled;
  if (a.x <= inner.x) {
    travelled = q.y < 0.0 ? halfSize.x + q.x : width + height + halfSize.x - q.x;
  } else if (a.y <= inner.y) {
    travelled = q.x > 0.0 ? width + halfSize.y + q.y : 2.0 * width + height + halfSize.y - q.y;
  } else {
    vec2 d = a - inner;
    if (q.x > 0.0 && q.y < 0.0) {
      travelled = halfSize.x + inner.x + atan(d.x, d.y) / QUARTER * arc;
    } else if (q.x > 0.0) {
      travelled = width + halfSize.y + inner.y + atan(d.y, d.x) / QUARTER * arc;
    } else if (q.y > 0.0) {
      travelled = width + height + halfSize.x + inner.x + atan(d.x, d.y) / QUARTER * arc;
    } else {
      travelled = 2.0 * width + height + halfSize.y + inner.y + atan(d.y, d.x) / QUARTER * arc;
    }
  }
  return fract(travelled / uPerimeter);
}

float interleaved(vec2 p) {
  return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

float guardFactor(vec2 css, float brightness) {
  float factor = 1.0;
  for (int i = 0; i < GUARDS; i++) {
    vec4 g = uGuards[i];
    if (g.z <= 0.0) continue;
    vec2 d = max(abs(css - (g.xy + g.zw * 0.5)) - (g.zw * 0.5 + GUARD_PAD), 0.0);
    float weight = 1.0 - smoothstep(0.0, GUARD_FEATHER, length(d));
    factor = min(factor, 1.0 - weight);
  }
  return factor;
}

void main() {
  vec2 pixel = vec2(gl_FragCoord.x, uResolution.y - gl_FragCoord.y);
  vec2 css = pixel / uScale;
  vec2 halfSize = uRect.zw * 0.5;
  vec2 q = css - (uRect.xy + halfSize);
  float distance = roundedDistance(q, halfSize, uRadius);
  if (distance <= -MARGIN) {
    gl_FragColor = vec4(0.0);
    return;
  }

  float around = perimeterParam(q, halfSize);
  vec2 mod2 = texture2D(uMod, vec2(around, 0.5)).rg;
  float strength = 0.5 + mod2.x;
  float reach = 0.5 + mod2.y;
  float gap = max(distance, 0.0);

  vec4 scales = uScales * reach;
  vec4 response;
  response.x = 1.0 / (1.0 + exp(LOGISTIC * gap / scales.x));
  response.y = 1.0 / (1.0 + exp(LOGISTIC * gap / scales.y));
  response.z = 0.5 * exp(-gap / scales.z);
  response.w = 0.5 * exp(-gap / scales.w);
  vec4 gain = uWeights * response * (1.0 + uBreathing * (strength - 1.0));

  vec3 light = vec3(0.0);
  for (int i = 0; i < ${LOBE_COUNT}; i++) {
    vec3 stored = texture2D(uRings, vec2(around, (float(i) + 0.5) / ${LOBE_COUNT}.0)).rgb;
    vec3 ring = stored * stored * RING_RANGE;
    float g = i == 0 ? gain.x : i == 1 ? gain.y : i == 2 ? gain.z : gain.w;
    light += g * ring;
  }

  float poolDistance = roundedDistance(q - vec2(0.0, uPoolShape.y), halfSize, uRadius);
  float poolReach = max(poolDistance, 0.0) / uPoolShape.x;
  light += uPool.w * exp(-0.5 * poolReach * poolReach) * uPool.rgb;

  light *= smoothstep(-MARGIN, 0.0, distance);
  light *= uShadowGain * shadowTransmittance(css);

  float peak = max(max(light.r, light.g), light.b);
  float mapped = peak / (1.0 + peak);
  float scale = peak > 0.000001 ? 1.0 / (1.0 + peak) : 0.0;
  float brightness = scale * dot(light, vec3(0.2126, 0.7152, 0.0722));
  scale *= guardFactor(css, brightness);
  vec3 colour = encode(light * scale);

  float gate = min(1.0, mapped * DITHER_GATE);
  float noise = (interleaved(pixel) + interleaved(pixel + 5.588238) - 1.0) / 255.0 * gate;
  colour = clamp(colour + noise, 0.0, 1.0);
  gl_FragColor = vec4(colour, max(max(colour.r, colour.g), colour.b));
}
`;

function compile(
  gl: WebGLRenderingContext,
  type: number,
  source: string,
): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("WebGL shader allocation failed");
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader);
    gl.deleteShader(shader);
    throw new Error(`WebGL shader failed: ${log}`);
  }
  return shader;
}

interface Resources {
  program: WebGLProgram;
  buffer: WebGLBuffer;
  rings: WebGLTexture;
  modulation: WebGLTexture;
  uniforms: Record<string, WebGLUniformLocation | null>;
}

const ARRAY_UNIFORMS = new Set([
  "uGuards",
  "uCaps",
  "uShadowBlobs",
  "uShadowDepth",
]);

const UNIFORMS = [
  "uResolution",
  "uScale",
  "uRect",
  "uRadius",
  "uPerimeter",
  "uScales",
  "uWeights",
  "uBreathing",
  "uPool",
  "uPoolShape",
  "uGuards",
  "uCaps",
  "uRings",
  "uMod",
  "uShadowGain",
  "uShadowBlobs",
  "uShadowDepth",
];

function configureTexture(gl: WebGLRenderingContext, texture: WebGLTexture) {
  gl.bindTexture(gl.TEXTURE_2D, texture);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
}

export class GlRadiance implements Radiance {
  get minFrameMs() {
    return this.fallback ? CANVAS_FRAME_MS : 0;
  }
  private resources: Resources | null = null;
  private scene: RadianceScene | null = null;
  private readonly table = createModulation(0);
  private width = 0;
  private height = 0;
  private fallback: CanvasRadiance | null = null;
  private fallbackCanvas: HTMLCanvasElement | null = null;

  private constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly gl: WebGLRenderingContext,
    private readonly onRestored: () => void,
  ) {
    canvas.addEventListener("webglcontextlost", this.handleLost);
    canvas.addEventListener("webglcontextrestored", this.handleRestored);
    this.resources = this.build();
  }

  static create(
    canvas: HTMLCanvasElement,
    onRestored: () => void,
  ): GlRadiance | null {
    const gl = canvas.getContext("webgl", {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: true,
      powerPreference: "low-power",
    });
    if (!gl) return null;
    try {
      return new GlRadiance(canvas, gl, onRestored);
    } catch {
      return null;
    }
  }

  private build(): Resources {
    const gl = this.gl;
    const program = gl.createProgram();
    if (!program) throw new Error("WebGL program allocation failed");
    const vertex = compile(gl, gl.VERTEX_SHADER, VERTEX_SOURCE);
    const fragment = compile(gl, gl.FRAGMENT_SHADER, FRAGMENT_SOURCE);
    gl.attachShader(program, vertex);
    gl.attachShader(program, fragment);
    gl.linkProgram(program);
    gl.deleteShader(vertex);
    gl.deleteShader(fragment);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(`WebGL link failed: ${gl.getProgramInfoLog(program)}`);
    }

    const buffer = gl.createBuffer();
    const rings = gl.createTexture();
    const modulation = gl.createTexture();
    if (!buffer || !rings || !modulation) {
      throw new Error("WebGL allocation failed");
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 3, -1, -1, 3]),
      gl.STATIC_DRAW,
    );
    configureTexture(gl, rings);
    configureTexture(gl, modulation);

    const uniforms = Object.fromEntries(
      UNIFORMS.map(name => [
        name,
        gl.getUniformLocation(
          program,
          ARRAY_UNIFORMS.has(name) ? `${name}[0]` : name,
        ),
      ]),
    );
    gl.useProgram(program);
    const position = gl.getAttribLocation(program, "aPosition");
    gl.enableVertexAttribArray(position);
    gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
    gl.uniform1i(uniforms.uRings, 0);
    gl.uniform1i(uniforms.uMod, 1);
    gl.disable(gl.BLEND);
    gl.disable(gl.DEPTH_TEST);

    const resources = { program, buffer, rings, modulation, uniforms };
    if (this.scene) this.upload(resources, this.scene);
    return resources;
  }

  private upload(resources: Resources, scene: RadianceScene) {
    const gl = this.gl;
    const { uniforms } = resources;
    const { rect } = scene.geometry;
    gl.useProgram(resources.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, resources.rings);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGB,
      EDGE_TEXELS,
      LOBE_COUNT,
      0,
      gl.RGB,
      gl.UNSIGNED_BYTE,
      scene.rings,
    );
    gl.uniform4f(uniforms.uRect, rect.x, rect.y, rect.width, rect.height);
    gl.uniform1f(uniforms.uRadius, scene.radius);
    gl.uniform1f(uniforms.uPerimeter, scene.perimeter);
    gl.uniform4fv(uniforms.uScales, scene.scales);
    gl.uniform4fv(uniforms.uWeights, scene.weights);
    gl.uniform4f(
      uniforms.uBreathing,
      LOBES[0].breathing,
      LOBES[1].breathing,
      LOBES[2].breathing,
      LOBES[3].breathing,
    );
    gl.uniform4f(
      uniforms.uPool,
      scene.poolColour[0],
      scene.poolColour[1],
      scene.poolColour[2],
      scene.poolWeight,
    );
    gl.uniform2f(uniforms.uPoolShape, scene.poolSpread, scene.poolDrop);
    const guards = new Float32Array(MAX_GUARDS * 4);
    const caps = new Float32Array(MAX_GUARDS);
    scene.guards.forEach((guard, index) => {
      guards.set([guard.x, guard.y, guard.width, guard.height], index * 4);
      caps[index] = guard.cap;
    });
    gl.uniform4fv(uniforms.uGuards, guards);
    gl.uniform1fv(uniforms.uCaps, caps);
  }

  private readonly handleLost = (event: Event) => {
    event.preventDefault();
    this.resources = null;
    if (this.fallback) return;
    const fallbackCanvas = this.canvas.cloneNode(false) as HTMLCanvasElement;
    const fallback = CanvasRadiance.create(fallbackCanvas);
    if (!fallback) return;
    this.canvas.before(fallbackCanvas);
    this.canvas.style.visibility = "hidden";
    this.fallbackCanvas = fallbackCanvas;
    this.fallback = fallback;
    if (this.scene) fallback.setScene(this.scene);
    this.onRestored();
  };

  private clearFallback() {
    this.fallback?.dispose();
    this.fallbackCanvas?.remove();
    this.fallback = null;
    this.fallbackCanvas = null;
    this.canvas.style.visibility = "";
  }

  private readonly handleRestored = () => {
    this.resources = this.build();
    this.clearFallback();
    this.onRestored();
  };

  setScene(scene: RadianceScene) {
    this.scene = scene;
    const width = Math.max(1, Math.round(scene.geometry.width * GL_SCALE));
    const height = Math.max(1, Math.round(scene.geometry.height * GL_SCALE));
    this.width = width;
    this.height = height;
    if (this.canvas.width !== width) this.canvas.width = width;
    if (this.canvas.height !== height) this.canvas.height = height;
    this.gl.viewport(0, 0, width, height);
    if (this.resources) this.upload(this.resources, scene);
    this.fallback?.setScene(scene);
  }

  draw(seconds: number, still: boolean, shade?: PassingShadow) {
    if (this.fallback) {
      this.fallback.draw(seconds, still, shade);
      return;
    }
    const resources = this.resources;
    const scene = this.scene;
    if (!resources || !scene) return;
    const gl = this.gl;
    const speed = shade?.speed ?? 1;
    fillModulation(still ? STATIC_TIME : seconds * speed, this.table);
    gl.useProgram(resources.program);
    this.uploadShade(resources, shade);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, resources.modulation);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      MOD_TEXELS,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      this.table,
    );
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform2f(resources.uniforms.uResolution, this.width, this.height);
    gl.uniform1f(resources.uniforms.uScale, GL_SCALE);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  private uploadShade(resources: Resources, shade?: PassingShadow) {
    const gl = this.gl;
    const { uniforms } = resources;
    const blobs = new Float32Array(MAX_SHADOW_BLOBS * 4);
    const depths = new Float32Array(MAX_SHADOW_BLOBS);
    shade?.blobs.slice(0, MAX_SHADOW_BLOBS).forEach((blob, index) => {
      blobs.set([blob.x, blob.y, blob.radius, blob.soft], index * 4);
      depths[index] = blob.depth;
    });
    gl.uniform1f(uniforms.uShadowGain, shade?.gain ?? 1);
    gl.uniform4fv(uniforms.uShadowBlobs, blobs);
    gl.uniform1fv(uniforms.uShadowDepth, depths);
  }

  dispose() {
    this.canvas.removeEventListener("webglcontextlost", this.handleLost);
    this.canvas.removeEventListener(
      "webglcontextrestored",
      this.handleRestored,
    );
    this.clearFallback();
    if (this.resources && !this.gl.isContextLost()) {
      this.gl.deleteProgram(this.resources.program);
      this.gl.deleteBuffer(this.resources.buffer);
      this.gl.deleteTexture(this.resources.rings);
      this.gl.deleteTexture(this.resources.modulation);
    }
    this.resources = null;
  }
}

export class CanvasRadiance implements Radiance {
  readonly minFrameMs = CANVAS_FRAME_MS;
  private scene: RadianceScene | null = null;
  private image: ImageData | null = null;
  private colour = new Float32Array(0);
  private readonly table = createModulation(0);

  private constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly context: CanvasRenderingContext2D,
  ) {}

  static create(canvas: HTMLCanvasElement): CanvasRadiance | null {
    const context = canvas.getContext("2d");
    return context ? new CanvasRadiance(canvas, context) : null;
  }

  setScene(scene: RadianceScene) {
    this.scene = scene;
    const width = Math.max(1, Math.round(scene.geometry.width * CANVAS_SCALE));
    const height = Math.max(
      1,
      Math.round(scene.geometry.height * CANVAS_SCALE),
    );
    this.canvas.width = width;
    this.canvas.height = height;
    this.image = this.context.createImageData(width, height);
    this.colour = new Float32Array(width * height * 3);
  }

  draw(seconds: number, still: boolean, shade?: PassingShadow) {
    const scene = this.scene;
    const image = this.image;
    if (!scene || !image) return;
    const { width, height } = image;
    const speed = shade?.speed ?? 1;
    fillModulation(still ? STATIC_TIME : seconds * speed, this.table);
    renderRadiance(
      scene,
      this.table,
      width,
      height,
      CANVAS_SCALE,
      this.colour,
      shade,
    );
    const pixels = image.data;
    for (let index = 0; index < width * height; index++) {
      const r = this.colour[index * 3];
      const g = this.colour[index * 3 + 1];
      const b = this.colour[index * 3 + 2];
      const peak = Math.max(r, g, b);
      const target = index * 4;
      if (peak <= 0) {
        pixels[target + 3] = 0;
        continue;
      }
      pixels[target] = Math.round((r / peak) * 255);
      pixels[target + 1] = Math.round((g / peak) * 255);
      pixels[target + 2] = Math.round((b / peak) * 255);
      pixels[target + 3] = Math.round(peak * 255);
    }
    this.context.putImageData(image, 0, 0);
  }

  dispose() {
    this.scene = null;
    this.image = null;
  }
}

export function createRadiance(
  canvas: HTMLCanvasElement,
  onRestored: () => void,
): Radiance | null {
  return GlRadiance.create(canvas, onRestored);
}

export function createFallbackRadiance(
  canvas: HTMLCanvasElement,
): Radiance | null {
  return CanvasRadiance.create(canvas);
}
