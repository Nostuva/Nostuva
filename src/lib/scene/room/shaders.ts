const HEADER = `#version 300 es
precision highp float;
precision highp int;
`;

const UNIFORMS = `
uniform vec4 uView;
uniform vec2 uCanvas;
uniform float uExact;
`;

const VIEW = `${UNIFORMS}
vec4 clipOf(vec2 master) {
  vec2 p = master * uView.x + uView.yz;
  return vec4(p.x / uCanvas.x * 2.0 - 1.0, 1.0 - p.y / uCanvas.y * 2.0, 0.0, 1.0);
}
`;

const PIXEL = `${UNIFORMS}
vec2 masterAt() {
  vec2 p = vec2(gl_FragCoord.x, uCanvas.y - gl_FragCoord.y);
  return (p - uView.yz) / uView.x;
}
vec2 cell() {
  vec2 m = masterAt();
  return uExact > 0.5 ? floor(m) : m - 0.5;
}
`;

const CORNERS = `
const vec2 CORNER[6] = vec2[6](vec2(0,0), vec2(1,0), vec2(0,1), vec2(0,1), vec2(1,0), vec2(1,1));
`;

const OPENCV_STEP = `
vec2 tabulated(vec2 source) {
  return floor(source * 32.0 + 0.5) / 32.0;
}
`;

export const PLATE_VERTEX = `${HEADER}${VIEW}${CORNERS}
uniform vec4 uRect;
out vec2 vUv;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vUv = corner;
  gl_Position = clipOf(uRect.xy + corner * uRect.zw);
}`;

export const PLATE_FRAGMENT = `${HEADER}
uniform sampler2D uTexture;
uniform vec4 uUvRect;
uniform float uOpacity;
uniform float uStraight;
in vec2 vUv;
out vec4 colour;
void main() {
  vec4 c = texture(uTexture, uUvRect.xy + vUv * uUvRect.zw);
  colour = uStraight > 0.5 ? vec4(c.rgb, c.a * uOpacity) : c * uOpacity;
}`;

export const LIGHT_FRAGMENT = `${HEADER}
uniform sampler2D uTexture;
uniform vec3 uPick;
uniform float uAmount;
uniform vec3 uWarm;
in vec2 vUv;
out vec4 colour;
void main() {
  float gain = dot(texture(uTexture, vUv).rgb, uPick);
  colour = vec4(uWarm * gain * uAmount, 0.0);
}`;

export const STREAK_VERTEX = `${HEADER}${VIEW}${CORNERS}
layout(location = 0) in vec4 aA;
uniform float uSlope;
uniform float uSteps;
flat out vec4 vA;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vA = aA;
  float pad = 2.0 + 2.0 / uView.x;
  vec2 low = vec2(aA.x - uSlope * uSteps - pad, aA.y - uSteps - pad);
  vec2 high = vec2(aA.x + pad, aA.y + pad);
  gl_Position = clipOf(mix(low, high, corner));
}`;

export const STREAK_FRAGMENT = `${HEADER}${PIXEL}
flat in vec4 vA;
uniform float uSlope;
uniform float uSteps;
uniform vec4 uChannel;
out vec4 colour;
void main() {
  vec2 p = cell();
  float k = uExact > 0.5 ? floor(vA.y - p.y) : vA.y - p.y;
  if (k < 0.0 || k >= vA.z || k >= uSteps) discard;
  float along = clamp(k / max(vA.z, 1.0), 0.0, 1.0);
  float x = vA.x - uSlope * k;
  float reach = uExact > 0.5 ? 1.0 : max(1.0, 1.0 / uView.x);
  float weight = max(0.0, 1.0 - abs(p.x - x) / reach) / reach;
  colour = uChannel * (vA.w * pow(1.0 - along, 1.3) * weight);
}`;

export const RING_VERTEX = `${HEADER}${VIEW}${CORNERS}
layout(location = 0) in vec4 aA;
flat out vec4 vA;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vA = aA;
  vec2 reach = floor(vec2(aA.z + 4.0, aA.z * 0.32 + 4.0)) + 1.0 + 2.0 / uView.x;
  vec2 centre = floor(aA.xy);
  gl_Position = clipOf(mix(centre - reach, centre + reach + 1.0, corner));
}`;

export const RING_FRAGMENT = `${HEADER}${PIXEL}
flat in vec4 vA;
uniform vec4 uChannel;
out vec4 colour;
void main() {
  vec2 p = cell();
  vec2 limit = floor(vec2(vA.z + 4.0, vA.z * 0.32 + 4.0));
  if (uExact > 0.5 && any(greaterThan(abs(p - floor(vA.xy)), limit))) discard;
  vec2 d = vec2(p.x - vA.x, (p.y - vA.y) / 0.32);
  colour = uChannel * (vA.w * exp(-pow((length(d) - vA.z) / 1.15, 2.0)));
}`;

export const RAIN_FRAGMENT = `${HEADER}${PIXEL}
uniform sampler2D uAlphas;
uniform sampler2D uMasks;
uniform vec4 uRect;
uniform vec3 uRippleColour;
uniform vec3 uFarColour;
uniform vec3 uNearColour;
uniform int uStage;
out vec4 colour;
void main() {
  vec4 a = texelFetch(uAlphas, ivec2(gl_FragCoord.xy), 0);
  vec3 masks = texture(uMasks, (masterAt() - uRect.xy) / uRect.zw).rgb;
  if (uStage == 0) {
    float ripple = a.r * masks.b;
    float far = a.g * masks.r;
    colour = vec4(uRippleColour * ripple * (1.0 - far) + uFarColour * far, 1.0 - (1.0 - ripple) * (1.0 - far));
  } else {
    float near = a.b * masks.r;
    colour = vec4(uNearColour * near, near);
  }
}`;

export const SPOT_VERTEX = `${HEADER}${VIEW}${CORNERS}
layout(location = 0) in vec4 aBox;
layout(location = 1) in vec4 aA;
layout(location = 2) in float aB;
flat out vec4 vA;
flat out float vB;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vA = aA;
  vB = aB;
  vec2 pad = vec2(uExact > 0.5 ? 0.0 : 1.0 / uView.x);
  gl_Position = clipOf(mix(aBox.xy - pad, aBox.zw + pad, corner));
}`;

export const SPOT_FRAGMENT = `${HEADER}${PIXEL}
flat in vec4 vA;
flat in float vB;
uniform vec3 uColours[5];
out vec4 colour;
void main() {
  vec2 p = cell();
  int kind = int(vA.x + 0.5);
  float strength = vA.y;
  vec2 centre = vA.zw;
  float a;
  if (kind == 0) {
    a = strength;
  } else if (kind == 1) {
    vec2 d = vec2(p.x - centre.x, (p.y - centre.y) / 1.25);
    a = exp(-dot(d, d) / (2.0 * vB * vB)) * strength;
  } else if (kind == 2) {
    vec2 d = p - centre;
    a = exp(-dot(d, d) / (vB > 0.0 ? vB : 1.3)) * strength;
  } else if (kind == 3) {
    float k = centre.y - p.y;
    if (k < 0.0 || k >= vB) discard;
    a = strength * (1.0 - k / vB) * max(0.0, 1.0 - abs(p.x - centre.x));
  } else {
    vec2 d = p - centre;
    a = exp(-(d.x * d.x / 2.4 + d.y * d.y / 1.2)) * strength;
  }
  colour = vec4(uColours[kind] * a, a);
}`;

export const TURN_VERTEX = `${HEADER}${VIEW}${CORNERS}
layout(location = 0) in vec4 aBox;
layout(location = 1) in vec4 aRow0;
layout(location = 2) in vec4 aRow1;
flat out vec4 vRow0;
flat out vec4 vRow1;
flat out vec2 vOrigin;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vRow0 = aRow0;
  vRow1 = aRow1;
  vOrigin = aBox.xy;
  gl_Position = clipOf(mix(aBox.xy, aBox.zw, corner));
}`;

export const TURN_FRAGMENT = `${HEADER}${PIXEL}${OPENCV_STEP}
flat in vec4 vRow0;
flat in vec4 vRow1;
flat in vec2 vOrigin;
uniform sampler2D uTile;
uniform sampler2D uMasks;
uniform vec4 uMaskRect;
uniform float uUseMask;
out vec4 colour;
vec4 premultipliedAt(ivec2 texel, ivec2 size) {
  if (texel.x < 0 || texel.y < 0 || texel.x >= size.x || texel.y >= size.y) return vec4(0.0);
  vec4 c = texelFetch(uTile, texel, 0);
  return vec4(c.rgb * c.a, c.a);
}
void main() {
  vec2 p = cell();
  vec2 u = p - vOrigin;
  vec2 source = tabulated(vec2(dot(vRow0.xy, u) + vRow0.z, dot(vRow1.xy, u) + vRow1.z));
  ivec2 size = textureSize(uTile, 0);
  vec2 base = floor(source);
  vec2 f = source - base;
  ivec2 b = ivec2(base);
  vec4 c = mix(
    mix(premultipliedAt(b, size), premultipliedAt(b + ivec2(1, 0), size), f.x),
    mix(premultipliedAt(b + ivec2(0, 1), size), premultipliedAt(b + ivec2(1, 1), size), f.x),
    f.y);
  float factor = vRow0.w;
  if (uUseMask > 0.5) {
    vec2 uv = (p + 0.5 - uMaskRect.xy) / uMaskRect.zw;
    factor *= all(greaterThanEqual(uv, vec2(0.0))) && all(lessThan(uv, vec2(1.0))) ? texture(uMasks, uv).g : 0.0;
  } else if (c.a <= 1.0 / 255.0) {
    c.rgb = vec3(0.0);
  }
  colour = c * factor;
}`;

const LAYER = `
uniform vec4 uBox;
ivec2 local() {
  return ivec2(gl_FragCoord.xy);
}
`;

const CUBIC = `
vec4 keys(float t) {
  const float a = -0.75;
  float t1 = t + 1.0;
  float t2 = 1.0 - t;
  float t3 = 2.0 - t;
  return vec4(
    ((a * t1 - 5.0 * a) * t1 + 8.0 * a) * t1 - 4.0 * a,
    ((a + 2.0) * t - (a + 3.0)) * t * t + 1.0,
    ((a + 2.0) * t2 - (a + 3.0)) * t2 * t2 + 1.0,
    ((a * t3 - 5.0 * a) * t3 + 8.0 * a) * t3 - 4.0 * a);
}
`;

export const FULL_VERTEX = `${HEADER}${CORNERS}
void main() {
  vec2 corner = CORNER[gl_VertexID];
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

export const UPSCALE_FRAGMENT = `${HEADER}${LAYER}${CUBIC}${OPENCV_STEP}
uniform sampler2D uImage;
uniform vec4 uTakeBox;
uniform vec2 uScale;
out vec4 colour;
vec4 at(ivec2 texel, ivec2 size) {
  return texelFetch(uImage, clamp(texel, ivec2(0), size - 1), 0);
}
void main() {
  ivec2 size = textureSize(uImage, 0);
  vec2 desktop = uBox.xy + vec2(local());
  vec2 source = tabulated((desktop + 0.5) / uScale - 0.5 - uTakeBox.xy);
  vec2 base = floor(source);
  vec2 t = source - base;
  ivec2 b = ivec2(base);
  vec4 wx = keys(t.x);
  vec4 wy = keys(t.y);
  vec3 rgb = vec3(0.0);
  for (int j = 0; j < 4; j++) {
    vec3 row = vec3(0.0);
    for (int i = 0; i < 4; i++) row += at(b + ivec2(i - 1, j - 1), size).rgb * wx[i];
    rgb += row * wy[j];
  }
  float alpha = mix(
    mix(at(b, size).a, at(b + ivec2(1, 0), size).a, t.x),
    mix(at(b + ivec2(0, 1), size).a, at(b + ivec2(1, 1), size).a, t.x),
    t.y);
  colour = vec4(rgb, clamp(alpha, 0.0, 1.0));
}`;

const GAUSS = `
uniform float uWeights[6];
int mirror(int i, int n) {
  if (n == 1) return 0;
  int period = 2 * n - 2;
  i = i % period;
  if (i < 0) i += period;
  return i < n ? i : period - i;
}
`;

export const BLUR_FRAGMENT = `${HEADER}${LAYER}${GAUSS}
uniform sampler2D uSource;
uniform ivec2 uSize;
out vec4 colour;
void main() {
  ivec2 p = local();
  vec3 sum = texelFetch(uSource, p, 0).rgb * uWeights[0];
  for (int k = 1; k <= 5; k++) {
    sum += texelFetch(uSource, ivec2(mirror(p.x - k, uSize.x), p.y), 0).rgb * uWeights[k];
    sum += texelFetch(uSource, ivec2(mirror(p.x + k, uSize.x), p.y), 0).rgb * uWeights[k];
  }
  colour = vec4(sum, 1.0);
}`;

export const SHARPEN_FRAGMENT = `${HEADER}${LAYER}${GAUSS}
uniform sampler2D uUp;
uniform sampler2D uBlurred;
uniform ivec2 uSize;
uniform float uAmount;
uniform float uGrain;
uniform sampler2D uFresh;
uniform vec2 uFreshShift;
uniform vec3 uTint;
out vec4 colour;
void main() {
  ivec2 p = local();
  vec4 up = texelFetch(uUp, p, 0);
  vec3 blurred = texelFetch(uBlurred, p, 0).rgb * uWeights[0];
  for (int k = 1; k <= 5; k++) {
    blurred += texelFetch(uBlurred, ivec2(p.x, mirror(p.y - k, uSize.y)), 0).rgb * uWeights[k];
    blurred += texelFetch(uBlurred, ivec2(p.x, mirror(p.y + k, uSize.y)), 0).rgb * uWeights[k];
  }
  vec3 rgb = up.rgb + uAmount * (up.rgb - blurred);
  if (uGrain > 0.5) {
    ivec2 desktop = ivec2(uBox.xy) + p;
    ivec2 grainSize = textureSize(uFresh, 0);
    ivec2 g = (desktop + ivec2(uFreshShift)) % grainSize;
    rgb += (texelFetch(uFresh, g, 0).r * 255.0 - 128.0) / 8.0 * uTint / 255.0;
  }
  colour = vec4(rgb, up.a);
}`;

export const STIR_FRAGMENT = `${HEADER}${LAYER}
uniform sampler2D uRest;
uniform sampler2D uStir;
uniform vec4 uStirBox;
uniform float uHasStir;
out vec4 colour;
void main() {
  ivec2 p = local();
  vec4 c = texelFetch(uRest, p, 0);
  ivec2 q = p - ivec2(uStirBox.xy);
  if (uHasStir > 0.5 && q.x >= 0 && q.y >= 0 && q.x < int(uStirBox.z) && q.y < int(uStirBox.w)) {
    vec4 s = texelFetch(uStir, q, 0);
    c.rgb = mix(c.rgb, s.rgb, s.a);
    c.a = max(c.a, s.a);
  }
  colour = c;
}`;

export const BREATH_FRAGMENT = `${HEADER}${LAYER}${CUBIC}${OPENCV_STEP}
uniform sampler2D uSource;
uniform vec4 uBreathBox;
uniform float uRise;
uniform float uGrain;
uniform sampler2D uStill;
uniform vec3 uTint;
out vec4 colour;
void main() {
  ivec2 p = local();
  ivec2 q = p - ivec2(uBreathBox.xy);
  int h = int(uBreathBox.w);
  vec4 c;
  if (q.x >= 0 && q.y >= 0 && q.x < int(uBreathBox.z) && q.y < h) {
    float source = tabulated(vec2((float(q.y) + uRise * float(h)) / (1.0 + uRise))).x;
    float base = floor(source);
    vec4 w = keys(source - base);
    c = vec4(0.0);
    for (int j = 0; j < 4; j++) {
      int row = clamp(int(base) + j - 1, 0, h - 1);
      c += texelFetch(uSource, ivec2(p.x, row + int(uBreathBox.y)), 0) * w[j];
    }
  } else {
    c = texelFetch(uSource, p, 0);
  }
  if (uGrain > 0.5) c.rgb += (texelFetch(uStill, p, 0).r * 255.0 - 128.0) / 8.0 * uTint / 255.0;
  colour = c;
}`;

export const VEIL_FRAGMENT = `${HEADER}
uniform vec2 uCanvas;
uniform float uDarkness;
uniform float uCover;
uniform vec4 uEdges;
out vec4 colour;
void main() {
  vec2 p = vec2(gl_FragCoord.x, uCanvas.y - gl_FragCoord.y) / uCanvas;
  float inner = 1.0 - length(p - 0.5) / 0.70710678;
  float shadow = smoothstep(0.0, 1.0, uDarkness * 2.0 - inner);
  float x = gl_FragCoord.x;
  float left = uEdges.z > 0.0 ? smoothstep(0.0, uEdges.z, x - uEdges.x) : step(uEdges.x, x);
  float right = uEdges.w > 0.0 ? smoothstep(0.0, uEdges.w, uEdges.y - x) : step(x, uEdges.y);
  float edge = 1.0 - left * right;
  float a = 1.0 - (1.0 - shadow) * (1.0 - uCover) * (1.0 - edge);
  colour = vec4(0.0, 0.0, 0.0, a);
}`;

export const SHADOW_VERTEX = `${HEADER}${VIEW}${CORNERS}
layout(location = 0) in vec4 aRect;
layout(location = 1) in vec4 aRow0;
layout(location = 2) in vec4 aRow1;
flat out vec4 vRect;
flat out vec4 vInverse0;
flat out vec4 vInverse1;
void main() {
  vec2 corner = CORNER[gl_VertexID];
  vRect = aRect;
  float det = aRow0.x * aRow1.y - aRow0.y * aRow1.x;
  vec2 a = vec2(aRow1.y, -aRow0.y) / det;
  vec2 d = vec2(-aRow1.x, aRow0.x) / det;
  vInverse0 = vec4(a, -(a.x * aRow0.z + a.y * aRow1.z), aRow0.w);
  vInverse1 = vec4(d, -(d.x * aRow0.z + d.y * aRow1.z), aRow1.w);
  vec2 sprite = mix(vec2(-2.0), aRect.zw + 1.0, corner);
  vec2 master = vec2(dot(aRow0.xy, sprite) + aRow0.z, dot(aRow1.xy, sprite) + aRow1.z);
  gl_Position = clipOf(master);
}`;

export const SHADOW_FRAGMENT = `${HEADER}${PIXEL}${OPENCV_STEP}
flat in vec4 vRect;
flat in vec4 vInverse0;
flat in vec4 vInverse1;
uniform highp sampler2DArray uLevels;
out vec4 colour;
float level(ivec2 b, vec2 f, int layer) {
  ivec2 size = ivec2(vRect.zw);
  float c[4];
  for (int i = 0; i < 4; i++) {
    ivec2 t = b + ivec2(i & 1, i >> 1);
    c[i] = t.x < 0 || t.y < 0 || t.x >= size.x || t.y >= size.y
      ? 0.0
      : texelFetch(uLevels, ivec3(ivec2(vRect.xy) + t, layer), 0).r;
  }
  return mix(mix(c[0], c[1], f.x), mix(c[2], c[3], f.x), f.y);
}
void main() {
  vec2 p = cell();
  vec2 source = tabulated(vec2(dot(vInverse0.xy, p) + vInverse0.z, dot(vInverse1.xy, p) + vInverse1.z));
  vec2 base = floor(source);
  vec2 f = source - base;
  ivec2 b = ivec2(base);
  float k = clamp(max(vInverse0.w, (1.0 / uView.x - 1.0) * 0.5), 0.0, 3.0);
  int low = int(floor(k));
  int high = min(low + 1, 3);
  float alpha = mix(level(b, f, low), level(b, f, high), k - float(low));
  colour = vec4(alpha * vInverse1.w);
}`;

export const AFTER_FRAGMENT = `${HEADER}
uniform sampler2D uPlate;
uniform sampler2D uPaper;
uniform sampler2D uLight;
uniform sampler2D uCoverage;
uniform float uBreath;
uniform float uFollow;
uniform vec3 uTint;
in vec2 vUv;
out vec4 colour;
void main() {
  vec3 c = texture(uPlate, vUv).rgb * (1.0 + (uBreath - 1.0) * texture(uLight, vUv).r);
  float coverage = texelFetch(uCoverage, ivec2(gl_FragCoord.xy), 0).r;
  float k = clamp(coverage * (1.0 + uFollow * (uBreath - 1.0)), 0.0, 1.0);
  c *= 1.0 - texture(uPaper, vUv).r * k * (1.0 - uTint);
  colour = vec4(c, 1.0);
}`;
