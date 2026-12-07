export const MAX_RINGS = 12;
export const MAX_DROPS = 12;
export const MAX_DUCKS = 2;
export const MAX_DUCK_RINGS = 20;
export const GUST_VECTORS = 56;
export const BAND_VECTORS = 40;

export const VERTEX = `#version 300 es
void main() {
  vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

export const FRAGMENT = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

uniform sampler2D uAfternoon;
uniform sampler2D uEvening;
uniform sampler2D uFoliage;
uniform sampler2D uBack;
uniform sampler2D uMasks;
uniform sampler2D uNoise;
uniform sampler2D uMist;
uniform sampler2D uFlow;
uniform sampler2D uDuck0;
uniform sampler2D uDuck1;
uniform sampler2D uPairA;
uniform sampler2D uPairE;
uniform sampler2D uDepth;
uniform sampler2D uMarksA;
uniform sampler2D uMarksE;
uniform sampler2D uReeds;
uniform vec4 uBedGust;
uniform vec2 uBedEarlier;
uniform ivec4 uMarksBox;
uniform bool uMarksOn;
uniform float uShown[13];

uniform vec2 uTilt;
uniform vec4 uCues;
uniform float uFocusNear;
uniform vec4 uLayerDepth;
uniform vec4 uLayerGain;
uniform vec2 uShadowOffset;
uniform vec4 uFraming;
uniform float uCanvasHeight;
uniform vec2 uEdges;
uniform vec2 uVeil;
uniform float uW;
uniform float uSeconds;
uniform float uMistAlpha;
uniform int uMistShift;
uniform int uGustCount;
uniform vec4 uGust[${GUST_VECTORS}];
uniform vec4 uBand[${BAND_VECTORS}];
uniform float uFps;
uniform float uFlowStep;
uniform float uLod;
uniform float uNoiseRange;
uniform int uMistTop;
uniform vec3 uMistColour;
uniform vec4 uWater;
uniform vec3 uRingGain;
uniform vec4 uRings[${MAX_RINGS}];
uniform int uRingCount;
uniform vec3 uDrops[${MAX_DROPS}];
uniform int uDropCount;
uniform vec4 uDuckBox[${MAX_DUCKS}];
uniform int uDuckCount;
uniform float uDuckRoll[${MAX_DUCKS}];
uniform vec4 uDuckWater[${MAX_DUCKS}];
uniform float uDuckLift[${MAX_DUCKS}];
uniform vec4 uDuckRings[${MAX_DUCK_RINGS}];
uniform vec4 uDuckRingStrength[${MAX_DUCK_RINGS / 4}];
uniform int uDuckRingCount;
uniform vec4 uDuckRingShape;
uniform vec4 uBowDirections[${MAX_DUCK_RINGS / 4}];
uniform vec3 uDuckRingLight;
uniform vec3 uReflect;
uniform vec4 uContact;

out vec4 outColour;

const vec2 MASTER = vec2(3840.0, 2160.0);
const ivec2 GRID = ivec2(1920, 1080);
const float TAU = 6.283185307179586;

vec2 uvOf(vec2 m) {
  return (m + 0.5) / MASTER;
}

vec2 onGrid(vec2 m) {
  return (m + 0.5) * 0.5 - 0.5;
}

vec2 fromGrid(vec2 g) {
  return (g + 0.5) * 2.0 - 0.5;
}

vec3 markCrop(sampler2D pair, sampler2D masks, vec2 q, vec2 size) {
  vec2 uv = (q + 0.5) / size;
  int index = int(round(texelFetch(masks, ivec2(clamp(floor(q + 0.5), vec2(0.0), size - 1.0)), 0).r * 255.0));
  float shown = index >= 1 && index <= 12 ? uShown[index] : 0.0;
  float margin = uLod > 0.0 ? exp2(ceil(uLod)) : 0.5;
  vec2 left = vec2(clamp(uv.x, margin / size.x, 1.0 - margin / size.x) * 0.5, uv.y);
  vec3 e = textureLod(pair, left, uLod).rgb;
  return e + (textureLod(pair, left + vec2(0.5, 0.0), uLod).rgb - e) * textureLod(masks, uv, 0.0).g * shown;
}

bool inMarks(vec2 m) {
  return uMarksOn && m.x >= float(uMarksBox.x) && m.y >= float(uMarksBox.y) && m.x < float(uMarksBox.z) - 1.0 && m.y < float(uMarksBox.w) - 1.0;
}

vec3 plateAt(vec2 m) {
  if (inMarks(m)) {
    vec2 q = m - vec2(uMarksBox.xy);
    vec2 size = vec2(uMarksBox.zw - uMarksBox.xy);
    return mix(markCrop(uPairA, uMarksA, q, size), markCrop(uPairE, uMarksE, q, size), uW) * 255.0;
  }
  vec2 uv = uvOf(m);
  return mix(textureLod(uAfternoon, uv, uLod).rgb, textureLod(uEvening, uv, uLod).rgb, uW) * 255.0;
}

float foliageAt(vec2 m) {
  vec2 alphas = textureLod(uFoliage, uvOf(m), uLod).rg;
  return mix(alphas.r, alphas.g, uW);
}

int layerAt(vec2 m) {
  ivec2 texel = ivec2(clamp(floor(m + 0.5), vec2(0.0), MASTER - 1.0));
  return int(round(texelFetch(uFoliage, texel, 0).b * 255.0)) / 2;
}

vec3 depthAt(vec2 m) {
  return texture(uDepth, uvOf(m)).rgb;
}

vec3 softPlate(vec2 m, float radius) {
  return 0.25 * (plateAt(m + vec2(radius, 0.0)) + plateAt(m - vec2(radius, 0.0)) + plateAt(m + vec2(0.0, radius)) + plateAt(m - vec2(0.0, radius)));
}

float reachAt(vec2 m) {
  ivec2 texel = ivec2(clamp(floor(m + 0.5), vec2(0.0), MASTER - 1.0));
  return float(int(round(texelFetch(uFoliage, texel, 0).b * 255.0)) % 2);
}

vec3 backAt(vec2 m, vec3 plate) {
  vec2 uv = uvOf(m);
  float x = clamp(uv.x, 0.5 / MASTER.x, 1.0 - 0.5 / MASTER.x) * 0.5;
  vec3 fill = mix(textureLod(uBack, vec2(x, uv.y), uLod).rgb, textureLod(uBack, vec2(x + 0.5, uv.y), uLod).rgb, uW) * 255.0;
  return mix(plate, fill, reachAt(m));
}

void axis(float position, int size, out int i0, out int i1, out float f) {
  float s = (position + 0.5) * 0.5 - 0.5;
  i0 = int(floor(s));
  f = s - float(i0);
  if (i0 < 0) { i0 = 0; f = 0.0; }
  if (i0 >= size - 1) { i0 = size - 1; f = 0.0; }
  i1 = min(i0 + 1, size - 1);
}

float flowValue(ivec2 q) {
  vec2 b = round(texelFetch(uFlow, q, 0).rg * 255.0);
  return (b.r * 256.0 + b.g - 32768.0) * uFlowStep;
}

vec2 flowTexel(ivec2 q) {
  return vec2(flowValue(q), flowValue(q + ivec2(GRID.x / 2, 0)));
}

vec2 flowAt(vec2 g) {
  int x0; int x1; int y0; int y1; float fx; float fy;
  axis(g.x, GRID.x / 2, x0, x1, fx);
  axis(g.y, GRID.y / 2, y0, y1, fy);
  vec2 a = flowTexel(ivec2(x0, y0));
  vec2 b = flowTexel(ivec2(x1, y0));
  vec2 c = flowTexel(ivec2(x0, y1));
  vec2 d = flowTexel(ivec2(x1, y1));
  return (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (c * (1.0 - fx) + d * fx) * fy;
}

// Reed bed wind, full reed clump (bed.glsl): uReeds holds front, back and hold paint offsets per light.
vec4 bedLayer(vec2 m,float band) {
  vec2 uv=(m-vec2(2111.5,623.5))/vec2(1344.0,1104.0);
  uv=clamp(uv,vec2(0.0004,0.00048),vec2(.9996,.99952));
  vec2 t=vec2(uv.x*.5,(uv.y+band)/3.0);
  vec4 v=mix(textureLod(uReeds,t,0.0),textureLod(uReeds,t+vec2(.5,0),0.0),uW);
  return vec4((255.0*v.rgb-128.0)*2.0,v.a);
}
float bedBank(float x) {
  float row=386.0;
  row+=4.0*clamp((x-110.0)/53.0,0.0,1.0);
  row+=5.0*clamp((x-163.0)/52.0,0.0,1.0);
  row+=12.0*clamp((x-215.0)/55.0,0.0,1.0);
  row+=13.0*clamp((x-270.0)/46.0,0.0,1.0);
  row+=2.0*clamp((x-316.0)/59.0,0.0,1.0);
  row+=2.0*clamp((x-375.0)/75.0,0.0,1.0);
  row+=-3.0*clamp((x-450.0)/51.0,0.0,1.0);
  row+=-11.0*clamp((x-501.0)/32.0,0.0,1.0);
  row+=-19.0*clamp((x-533.0)/29.0,0.0,1.0);
  row+=-12.0*clamp((x-562.0)/33.0,0.0,1.0);
  row+=13.0*clamp((x-595.0)/45.0,0.0,1.0);
  row+=4.0*clamp((x-640.0)/70.0,0.0,1.0);
  row+=-1.0*clamp((x-710.0)/71.0,0.0,1.0);
  row+=-1.0*clamp((x-781.0)/59.0,0.0,1.0);
  row+=-15.0*clamp((x-840.0)/53.0,0.0,1.0);
  row+=-13.0*clamp((x-893.0)/48.0,0.0,1.0);
  return row;
}
vec2 bendWind(float projectedX,float height,float below,float depth) {
  float a=.5+.5*sin(projectedX*.012-.6);
  float b=.5+.5*cos(projectedX*.022+.15);
  vec2 broad=mix(uBedGust.xy,uBedGust.zw,.13+.48*a);
  vec2 wind=mix(broad,uBedEarlier,.12*b+depth*.21);
  float range=.62+.14*cos(projectedX*.018)+.18*b+depth*.16;
  float bend=pow(clamp(height/305.0,0.0,1.13),1.13)*smoothstep(5.,42.,height);
  return wind*range*bend*mix(vec2(1.0),vec2(.84,-.72),below);
}
vec2 bedShift(vec2 m,float depth) {
  vec2 g=(m-vec2(2112.0,624.0))*.75;
  float bank=bedBank(g.x);
  float below=step(bank,g.y);
  float height=abs(bank-g.y)*mix(1.0,1.034,below);
  float projectedX=g.x+below*height*(.017+.019*sin(g.x/130.0));
  return bendWind(projectedX,height,below,depth);
}
vec3 bedPainting(vec2 m) {
  vec3 original=plateAt(m);
  if(m.x<2225.0 || m.x>3405.0 || m.y<659.0 || m.y>1690.0) return original;
  vec4 hold=bedLayer(m,2.0);
  if(hold.a>=.999) return original;
  vec4 f0=bedLayer(m,0.0),b0=bedLayer(m,1.0);
  vec2 qb=m+bedShift(m,0.0);
  vec2 qf=m+bedShift(m,1.0);
  vec4 fb=bedLayer(qb,0.0),bb=bedLayer(qb,1.0),ff=bedLayer(qf,0.0);
  if(max(max(f0.a,b0.a),max(bb.a,ff.a))<.00001) return original;
  vec3 back=original-hold.rgb-f0.rgb-b0.rgb;
  vec3 sampledBase=plateAt(qb)-bedLayer(qb,2.0).rgb-fb.rgb;
  vec3 sampledFront=plateAt(qf)-bedLayer(qf,2.0).rgb;
  vec3 movedBase=back+bb.rgb+(sampledBase-bb.rgb-back)*bb.a;
  vec3 result=movedBase+ff.rgb+(sampledFront-ff.rgb-movedBase)*ff.a;
  return mix(result,original,hold.a);
}

float gustAt(float seconds) {
  float position = seconds * uFps;
  float k = floor(position);
  float fraction = position - k;
  int i = int(mod(k, float(uGustCount)));
  int j = int(mod(k + 1.0, float(uGustCount)));
  float a = uGust[i / 4][i % 4];
  float b = uGust[j / 4][j % 4];
  return a + (b - a) * fraction;
}

float level(sampler2D image, ivec2 p, int channel) {
  return texelFetch(image, p, 0)[channel] * 2.0 * uNoiseRange - uNoiseRange;
}

float openAt(vec4 masks) {
  float from = uDuckRingLight.z;
  return clamp((masks.g - from) / (1.0 - from), 0.0, 1.0) * masks.b;
}

vec4 duckTexel(int i, vec2 m) {
  vec4 box = uDuckBox[i];
  float angle = uDuckRoll[i];
  vec2 pivot = vec2(uDuckWater[i].z,uDuckWater[i].x);
  m = pivot + mat2(cos(angle),-sin(angle),sin(angle),cos(angle))*(m-pivot);
  if (m.x < box.x - 0.5 || m.x >= box.z - 0.5 || m.y < box.y - 0.5 || m.y >= box.w - 0.5) return vec4(0.0);
  vec2 uv = (m - box.xy + 0.5) / (box.zw - box.xy);
  return i == 0 ? textureLod(uDuck0, uv, uLod) : textureLod(uDuck1, uv, uLod);
}

vec3 reflectedAt(vec2 m, vec3 plate) {
  for (int i = 0; i < ${MAX_DUCKS}; i++) {
    if (i >= uDuckCount) break;
    float line = uDuckWater[i].x;
    float reach = uReflect.z * uDuckWater[i].y;
    if (reach <= 0.0 || m.y < ceil(line) || m.y >= line + 4.0 * reach) continue;
    float below = m.y - line;
    float depth = smoothstep(0.0, 85.0, below);
    float bend = depth * (1.8 * sin(m.y * 0.105 + uSeconds * 1.4) + 0.8 * sin(m.y * 0.17 - uSeconds * 1.1));
    vec2 sampleAt = vec2(m.x + bend, line - below * 1.18);
    vec2 blur = vec2(1.0 + 1.7 * depth, 0.55 + depth);
    vec4 bird = 0.4 * duckTexel(i, sampleAt)
      + 0.2 * duckTexel(i, sampleAt + blur)
      + 0.2 * duckTexel(i, sampleAt - blur)
      + 0.1 * duckTexel(i, sampleAt + vec2(blur.x, -blur.y))
      + 0.1 * duckTexel(i, sampleAt - vec2(blur.x, -blur.y));
    if (bird.a == 0.0) continue;
    float f = uReflect.x * exp(-(m.y - line) / reach) * openAt(texture(uMasks, uvOf(m)));
    plate = plate * (1.0 - bird.a * f) + bird.rgb * 255.0 * uReflect.y * f;
  }
  return plate;
}

vec3 duckRings(vec2 q) {
  float sigma = uDuckRingShape.x;
  float trough = uDuckRingShape.y;
  float push = uDuckRingShape.z;
  float pad = 6.0 * sigma + 3.0;
  vec3 sum = vec3(0.0);
  for (int i = 0; i < ${MAX_DUCK_RINGS}; i++) {
    if (i >= uDuckRingCount) break;
    vec4 ring = uDuckRings[i];
    float a = ring.z;
    float b = ring.w;
    float x = q.x - ring.x;
    float ys = q.y - ring.y;
    if (abs(x) >= a + pad || abs(ys) >= b + pad) continue;
    vec2 scaled = vec2(x / a, ys / b);
    vec2 normal = vec2(x / (a * a), ys / (b * b));
    float n = length(scaled);
    float slope = length(normal);
    float u = (n - 1.0) * (slope > 0.0 ? n / slope : sqrt(a * b));
    float crest = u / sigma;
    float hollow = (u + 2.5 * sigma) / sigma;
    float w = (exp(-crest * crest) - trough * exp(-hollow * hollow)) * uDuckRingStrength[i / 4][i % 4];
    float direction = uBowDirections[i / 4][i % 4];
    if (direction != 0.0) w *= smoothstep(-.48, .64, direction * x / a);
    float k = 0.26 + 0.2 * clamp((ring.y - 540.0) / 360.0, 0.0, 1.0);
    float y = ys / k;
    float rho = sqrt(x * x + y * y) + 0.001;
    sum += vec3(push * w * x / rho, push * w * (y / rho) * k, w);
  }
  return sum;
}

float contactShade(vec2 m) {
  float dark = uContact.x;
  float fall = uContact.y;
  float reach = uContact.z;
  float edge = uContact.w;
  float shade = 1.0;
  for (int i = 0; i < ${MAX_DUCKS}; i++) {
    if (i >= uDuckCount) break;
    vec4 water = uDuckWater[i];
    float halfWidth = water.w;
    float across = abs(m.x - water.z);
    if (halfWidth <= 0.0 || across >= 1.25 * halfWidth) continue;
    float v = across / halfWidth;
    float lift = uDuckLift[i];
    float beyond = (v - 1.0) / 0.25;
    float near = water.x - lift * (v < 1.0 ? 1.0 - sqrt(1.0 - v * v) : exp(-beyond * beyond));
    float below = m.y - near;
    if (below <= -edge || below >= reach) continue;
    float taper = 1.0 - pow(across / (1.25 * halfWidth), 2.0);
    float band = smoothstep(0.0, 1.0, (below + edge) / edge) * exp(-max(below, 0.0) / fall) * smoothstep(0.0, 1.0, (reach - below) / edge) * taper;
    shade *= 1.0 - dark * band;
  }
  return shade;
}

void main() {
  vec2 frag = vec2(gl_FragCoord.x, uCanvasHeight - gl_FragCoord.y);
  vec2 screen = (frag - uFraming.yz) / uFraming.x - 0.5;
  vec2 m = screen - uTilt * depthAt(screen).r;
  m = screen - uTilt * depthAt(m).r;
  if (uTilt != vec2(0.0) && screen.x >= -0.5 && screen.y >= -0.5 && screen.x < MASTER.x - 0.5 && screen.y < MASTER.y - 0.5)
    m = clamp(m, vec2(0.0), MASTER - 1.0);
  if (m.x < -0.5 || m.y < -0.5 || m.x >= MASTER.x - 0.5 || m.y >= MASTER.y - 0.5) {
    outColour = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  vec2 g = onGrid(m);
  ivec2 p = clamp(ivec2(floor(g + 0.5)), ivec2(0), GRID - 1);
  vec4 masks = texture(uMasks, uvOf(m));
  float hold = masks.r;
  float pond = masks.g;
  float free = masks.b;

  vec3 here = depthAt(m);
  vec3 plate = plateAt(m);
  if (uCues.w > 0.0 && here.r < 0.2) plate = mix(plate, softPlate(m, 1.6), uCues.w);
  vec2 farWind = m + 2.0 * flowAt(g) * 0.3;
  bool farClear = reachAt(m) == 0.0 && reachAt(farWind) == 0.0;
  vec3 farPlate = uCues.w > 0.0 && here.r < 0.2 ? mix(plateAt(farWind), softPlate(farWind, 1.6), uCues.w) : plateAt(farWind);
  vec2 wind = 2.0 * flowAt(g);
  int layer = layerAt(m + wind);
  // Gain and plant depth vary smoothly over the picture: switched by the layer under the sample, they drew each leaf twice.
  float side = smoothstep(1450.0, 1650.0, m.x);
  float gain = mix(1.0, mix(uLayerGain.x, uLayerGain.y, side), uCues.x);
  float plantDepth = mix(uLayerDepth.x, uLayerDepth.y, side);
  vec2 q = m + wind * gain + uTilt * (here.r - plantDepth);
  vec3 swayed = plateAt(q);
  if (uFocusNear > 0.0 && layer == 4) swayed = mix(swayed, softPlate(q, 2.5), uFocusNear);
  float swayedAlpha = foliageAt(q);
  // Plain layer over its filled back: the difference form kept plate content around each leaf and carried it as a second outline.
  vec3 moved = mix(backAt(m, plate), swayed, swayedAlpha);
  if (uCues.x > 0.0 && here.r < 0.25 && g.y < 540.0 && swayedAlpha < 0.01 && farClear) moved = mix(moved, farPlate, uCues.x);

  if(m.x>=2225.0 && m.x<=3405.0 && m.y>=659.0 && m.y<=1690.0 && layerAt(m)!=2 && layerAt(q)!=2) moved=bedPainting(m);
  float held = max(hold, pond);
  if (inMarks(m)) held = max(held, texture(uMarksA, (m - vec2(uMarksBox.xy) + 0.5) / vec2(uMarksBox.zw - uMarksBox.xy)).b);
  vec3 colour = plate * held + moved * (1.0 - held);
  if (uCues.y > 0.0 && here.b > 0.0) {
    int column = (p.x + 3840 - uMistShift / 2) % 3840;
    float field = clamp(level(uMist, ivec2(column, clamp(p.y - 400, 0, 159)), 0) * 0.5 + 0.5, 0.0, 1.0);
    colour = mix(colour, uMistColour, here.b * (0.4 + 0.4 * field) * uCues.y * (1.0 - swayedAlpha) * (1.0 - 0.4 * uW));
  }
  if (uCues.z > 0.0 && here.g > 0.0) {
    vec2 leaf = m + uShadowOffset;
    vec2 leafWind = 2.0 * flowAt(onGrid(leaf));
    float shade = 0.0;
    for (int i = 0; i < 4; i++) {
      vec2 tap = leaf + leafWind + vec2(float(i % 2) * 16.0 - 8.0, float(i / 2) * 16.0 - 8.0);
      shade += layerAt(tap) == 1 ? foliageAt(tap) : 0.0;
    }
    colour *= 1.0 - here.g * shade * 0.25 * uCues.z * (0.18 + 0.32 * uW);
  }

  if (pond > 0.0) {
    float calm = uWater.x;
    float gain = uWater.y;
    float speed = uWater.z;
    float sparkleGain = uWater.w;
    float gust = gustAt(uSeconds - (g.x - 700.0) / speed);
    float amplitude = calm * (1.0 + gain * gust);
    float wavelength = 5.0 + 10.0 * clamp((g.y - 540.0) / 360.0, 0.0, 1.0);
    float phaseA = 3.0 * level(uNoise, p, 0);
    float phaseB = 2.0 * level(uNoise, p, 1);
    float chop = level(uNoise, p, 2);
    float dx = amplitude * (0.6 * sin(TAU * g.y / wavelength + 2.1 * uSeconds + phaseA)
      + 0.4 * sin(TAU * g.y / (wavelength * 1.7) - 1.3 * uSeconds + phaseB));
    float dy = 0.35 * amplitude * sin(TAU * g.y / (wavelength * 0.8) + 1.7 * uSeconds + phaseB);
    float sparkle = gust * chop * sin(9.0 * uSeconds + phaseA);

    float rdx = 0.0;
    float rdy = 0.0;
    float glow = 0.0;
    for (int i = 0; i < ${MAX_RINGS}; i++) {
      if (i >= uRingCount) break;
      vec4 ring = uRings[i];
      float aspect = 0.26 + 0.2 * clamp((ring.y - 540.0) / 360.0, 0.0, 1.0);
      float reach = float(int(ring.z + 30.0));
      float x0 = floor(max(ring.x - reach, 0.0));
      float x1 = floor(min(ring.x + reach, float(GRID.x)));
      float y0 = floor(max(ring.y - reach * aspect - 10.0, 0.0));
      float y1 = floor(min(ring.y + reach * aspect + 10.0, float(GRID.y)));
      if (g.x < x0 || g.x >= x1 || g.y < y0 || g.y >= y1) continue;
      float ox = g.x - ring.x;
      float oy = (g.y - ring.y) / aspect;
      float d = sqrt(ox * ox + oy * oy) + 0.001;
      float wave = sin(TAU * (d - ring.z) / 12.0) * exp(-pow((d - ring.z + 8.0) / 14.0, 2.0)) * ring.w;
      rdx += uRingGain.x * wave * ox / d;
      rdy += uRingGain.x * wave * oy / d * aspect;
      glow += uRingGain.y * wave;
    }

    float open = openAt(masks);
    vec3 duck = open > 0.0 && uDuckRingCount > 0 ? duckRings(g + uDuckRingShape.w * vec2(dx, dy)) : vec3(0.0);
    vec2 sampled = m + 2.0 * vec2(dx + rdx + duck.x * open, dy + rdy + duck.y * open) * free;
    vec3 water = bedPainting(sampled);
    if (open > 0.0 && uDuckCount > 0) water += (reflectedAt(m, water) - water) * open;
    water += (glow + sparkleGain * sparkle) * free * vec3(1.0, 1.0, 1.05);
    if (uMistAlpha > 0.0) {
      int row = p.y - uMistTop;
      if (row >= 0 && row < 160) {
        int column = (p.x + 3840 - uMistShift) % 3840;
        float field = level(uMist, ivec2(column, row), 0);
        float band = uBand[row / 4][row % 4];
        float layer = clamp(field * 0.5 + 0.5, 0.0, 1.0) * band * uMistAlpha;
        water = water * (1.0 - layer) + uMistColour * layer;
      }
    }
    if (open > 0.0) {
      float breakup = 1.0 - uDuckRingLight.y * (0.5 - 0.5 * clamp(chop / uNoiseRange, -1.0, 1.0));
      float slope = clamp(duck.z, -1.0, 1.0) * open * breakup;
      water += slope * uDuckRingLight.x * (vec3(118.0, 132.0, 128.0) + 0.40 * water);
      water *= 1.0 - (1.0 - contactShade(m)) * open;
    }
    colour = colour * (1.0 - pond) + water * pond;
  }

  for (int i = 0; i < ${MAX_DROPS}; i++) {
    if (i >= uDropCount) break;
    vec3 drop = uDrops[i];
    float len = min(3.0 + drop.z / uFps * 0.6, 14.0);
    int y0 = int(drop.y - len);
    int y1 = int(drop.y + 2.0);
    int x0 = int(drop.x);
    if (x0 < 0 || x0 >= GRID.x - 2 || y0 < 0 || y1 >= GRID.y) continue;
    if (p.x < x0 || p.x >= x0 + 2 || p.y < y0 || p.y >= y1) continue;
    vec3 total = vec3(0.0);
    for (int y = y0; y < y1; y++) {
      for (int x = x0 - 1; x <= x0 + 1; x++) total += plateAt(fromGrid(vec2(x, y)));
    }
    vec3 local = total / float((y1 - y0) * 3);
    colour = colour * 0.35 + min(local * 1.5 + 40.0, vec3(255.0)) * 0.65;
  }

  for (int i = 0; i < ${MAX_DUCKS}; i++) {
    if (i >= uDuckCount) break;
    vec4 bird = duckTexel(i, m);
    colour = colour * (1.0 - bird.a) + bird.rgb * 255.0;
  }

  float fade = 1.0;
  float left = (m.x + 0.5) * uFraming.x;
  float right = (MASTER.x - 0.5 - m.x) * uFraming.x;
  if (uEdges.x > 0.0) fade *= clamp(left / uEdges.x, 0.0, 1.0);
  if (uEdges.y > 0.0) fade *= clamp(right / uEdges.y, 0.0, 1.0);
  vec2 view = frag / vec2(uFraming.w, uCanvasHeight);
  float inner = 1.0 - length(view - 0.5) / 0.70710678;
  float shadow = smoothstep(0.0, 1.0, uVeil.x * 2.0 - inner);
  fade *= (1.0 - shadow) * (1.0 - uVeil.y);
  outColour = vec4(roundEven(clamp(colour, 0.0, 255.0)) / 255.0 * fade, 1.0);
}`;
