"use strict";

self.window = self;
self.HTMLCanvasElement = OffscreenCanvas;
self.document = { createElement: () => new OffscreenCanvas(1, 1) };
self.matchMedia = () => ({ matches: false });

const nativeGetContext = OffscreenCanvas.prototype.getContext;
let contextOptions = null;
OffscreenCanvas.prototype.getContext = function (kind, options) {
  return nativeGetContext.call(this, kind, kind === "2d" && contextOptions ? { ...contextOptions, ...options } : options);
};

importScripts(
  "scene.js",
  "option-h.js",
  "option-c.js",
  "option-s.js",
  "runtime.js",
  "stubs.js",
  "coast-library.js",
  "station.js",
  "ocean.js",
  "wagon.js",
  "director.js",
);

const BUSY_SECONDS = 90;
const SLOWEST_FRAME_MS = 1000 / 15;
const DRAW_SHARE = 0.25;
const MASK_SCALE = 0.25;
const MASK_OFFSET = 4096;
const PROBE_RATIO = 0.05;
const RESUME_MS = 3 * 60 * 1000;
const REPORT_MS = 5000;
const FRAME_SLACK_MS = 2;

const REDUCED_BELOW_ASPECT = 1.45;
const PACES = {
  slow: { speed: 0.75, hold: 1.35 },
  steady: { speed: 1, hold: 1 },
  lively: { speed: 1.5, hold: 0.6 },
};

self.geometry = function (W, H) {
  const portrait = W / H < REDUCED_BELOW_ASPECT;
  const F = Math.min(H, W * 1.6);
  const hY = H * 0.42, camH = 3.5;
  return {
    W, H, F, hY, camH, portrait,
    u: (F / 100) * (portrait ? 0.72 : 1),
    lw: Math.max(1, Math.min(1.5, F / 960)),
    floor: Math.max(12, F * 0.011),
    yOnWater: z => hY + (camH * F) / z,
    yAt: (z, h) => hY + ((camH - h) * F) / z,
    zAtY: y => (camH * F) / (y - hY),
    ppm: z => F / z,
  };
};

const sceneResize = Scene.prototype.resize;
Scene.prototype.resize = function () {
  this.dpr = this.stage.probing ? PROBE_RATIO : this.stage.dpr;
  sceneResize.call(this);
};
Scene.prototype.buildMask = function () {
  this.mask = this.stage.mask;
};

class NoteCycle extends NoteScenes.Cycle {
  schedule() {
    super.schedule();
    this.due = view.pinned ? Infinity : this.elapsed + (this.due - this.elapsed) * pace.hold;
  }
  buildCatalog() {
    for (const stage of this.stages) stage.probing = true;
    try {
      return super.buildCatalog();
    } finally {
      for (const stage of this.stages) stage.probing = false;
    }
  }
}

const view = {
  canvas: null,
  context: null,
  token: 0,
  width: 0,
  height: 0,
  ratio: 1,
  reducedMotion: false,
  running: false,
  detachedAt: 0,
  pinned: null,
  calm: false,
  private: false,
};
const text = { rects: new Float32Array(0), baseScroll: 0, scroll: 0, chrome: new Float32Array(0) };
let stage = null;
let cycle = null;
let seed = 868;
let maskLow = null;
let maskDirty = true;
let frameId = null;
let lastStep = 0;
let lastFrame = 0;
let frameDue = 0;
let lastReport = 0;
let lastWatch = 0;
const controls = { speed: 1, paused: false, watching: false, fps: 24, busyFps: 30, calmFps: 12 };
let pace = PACES.steady;
const WATCH_MS = 500;
let drawCost = 0;
const frameTimes = [];
const intervals = [];

function makeStage(width, height, ratio) {
  return {
    clientWidth: width,
    clientHeight: height,
    dpr: ratio,
    probing: false,
    dataset: {},
    mask: new OffscreenCanvas(Math.max(1, Math.round(width * ratio)), Math.max(1, Math.round(height * ratio))),
    getBoundingClientRect: () => ({ left: 0, top: 0, width, height }),
    querySelectorAll: () => [],
  };
}

function holdAfterOpening(id, remaining) {
  const settle = NoteScenes.scenes.get(id)?.settle ?? 90;
  return Math.max(remaining ?? 0, settle + 30);
}

function build(entry, opening) {
  cycle?.dispose();
  stage = makeStage(view.width, view.height, view.ratio);
  maskLow = null;
  maskDirty = true;
  cycle = new NoteCycle([stage], seed, {
    id: entry.scene,
    variant: entry.variant,
    stage: entry.stage,
    opening,
    reducedMotion: view.reducedMotion,
  });
  if (entry.remaining != null) cycle.due = cycle.elapsed + (opening ? holdAfterOpening(entry.scene, entry.remaining) : Math.max(30, entry.remaining));
}

function snapshot() {
  if (!cycle) return null;
  const target = cycle.change?.edge.target;
  if (target) return { seed, scene: target.id, variant: target.variant, stage: target.stage, remaining: null };
  const state = NoteScenes.state(cycle.current[0]);
  return { seed, scene: state.id, variant: state.variant, stage: state.stage, remaining: Math.max(0, cycle.due - cycle.elapsed) };
}

function paintMask() {
  maskDirty = false;
  const { clientWidth: width, clientHeight: height, dpr, mask } = stage;
  const F = Math.min(height, width * 1.6), pad = F * 0.008, blur = F * 0.012;
  const lowWidth = Math.ceil(width * MASK_SCALE) + 1, lowHeight = Math.ceil(height * MASK_SCALE) + 1;
  if (!maskLow || maskLow.width !== lowWidth || maskLow.height !== lowHeight) maskLow = new OffscreenCanvas(lowWidth, lowHeight);
  const low = maskLow.getContext("2d");
  low.setTransform(1, 0, 0, 1, 0, 0);
  low.clearRect(0, 0, lowWidth, lowHeight);
  low.setTransform(MASK_SCALE, 0, 0, MASK_SCALE, -MASK_OFFSET, 0);
  low.shadowColor = "#fff";
  low.shadowBlur = blur * MASK_SCALE * 2;
  low.shadowOffsetX = MASK_OFFSET;
  low.fillStyle = "#fff";
  low.beginPath();
  const shift = text.baseScroll - text.scroll, reach = pad + blur * 3;
  const rects = text.rects;
  for (let i = 0; i < rects.length; i += 4) {
    const y = rects[i + 1] + shift, h = rects[i + 3];
    if (y + h < -reach || y > height + reach) continue;
    low.rect(rects[i] - pad, y - pad * 0.6, rects[i + 2] + pad * 2, h + pad * 1.2);
  }
  const chrome = text.chrome;
  for (let i = 0; i < chrome.length; i += 4) low.rect(chrome[i] - pad, chrome[i + 1] - pad * 0.6, chrome[i + 2] + pad * 2, chrome[i + 3] + pad * 1.2);
  low.fill();
  const full = mask.getContext("2d");
  full.setTransform(1, 0, 0, 1, 0, 0);
  full.clearRect(0, 0, mask.width, mask.height);
  full.imageSmoothingEnabled = true;
  full.imageSmoothingQuality = "high";
  full.drawImage(maskLow, 0, 0, lowWidth, lowHeight, 0, 0, (lowWidth / MASK_SCALE) * dpr, (lowHeight / MASK_SCALE) * dpr);
}

function draw() {
  const ctx = view.context, canvas = view.canvas;
  if (maskDirty) paintMask();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalCompositeOperation = "source-over";
  ctx.globalAlpha = 1;
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.setTransform(view.ratio, 0, 0, view.ratio, 0, 0);
  const change = cycle.change;
  if (change) {
    const effect = change.effects[0];
    ctx.save();
    try {
      effect.render(ctx, clamp01(change.elapsed / effect.duration), change.elapsed);
    } finally {
      ctx.restore();
    }
  } else paintDirect(cycle.current[0], ctx);
}

function paintDirect(scene, ctx) {
  const own = scene.ctx;
  scene.ctx = ctx;
  try {
    scene.render();
  } finally {
    scene.ctx = own;
  }
}

function percentile(values, share) {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * share))];
}

function report(now) {
  if (now - lastReport < REPORT_MS) return;
  lastReport = now;
  const status = cycle.status();
  const named = !view.private;
  postMessage({
    type: "report",
    token: view.token,
    state: named ? snapshot() : null,
    stats: {
      scene: named ? [status.scene.id, status.scene.variant, status.scene.stage].join(" · ") : "",
      changing: named ? (status.changing?.transition ?? null) : null,
      nextIn: named ? status.nextIn : 0,
      drawMedian: percentile(frameTimes, 0.5),
      drawP95: percentile(frameTimes, 0.95),
      fps: intervals.length ? (1000 * intervals.length) / intervals.reduce((sum, ms) => sum + ms, 0) : 0,
    },
  });
  frameTimes.length = 0;
  intervals.length = 0;
}

function advance(seconds) {
  let left = seconds;
  while (left > 0) {
    const dt = Math.min(0.25, left);
    cycle.step(dt);
    left -= dt;
  }
}

function watchStatus() {
  const status = cycle.status();
  return {
    scene: status.scene.id,
    variant: status.scene.variant,
    stage: status.scene.stage,
    next: status.next,
    nextIn: status.nextIn,
    waiting: status.waiting,
    changing: status.changing,
    speed: controls.speed,
    paused: controls.paused,
    fps: controls.fps,
    busyFps: controls.busyFps,
    ratio: view.ratio,
    busy: busy(),
  };
}

function watch(now) {
  if (!controls.watching || now - lastWatch < WATCH_MS) return;
  lastWatch = now;
  postMessage({ type: "watch", token: view.token, status: watchStatus() });
}

function fail(error) {
  stop();
  postMessage({ type: "error", token: view.token, message: String(error?.stack ?? error) });
}

function busy() {
  return Boolean(cycle.change) || cycle.current[0].noteScene.age < BUSY_SECONDS;
}

function frameInterval() {
  const target = 1000 / (view.calm ? controls.calmFps : busy() ? controls.busyFps : controls.fps);
  return Math.min(Math.max(SLOWEST_FRAME_MS, target), Math.max(target, drawCost / DRAW_SHARE));
}

function schedule() {
  frameId = self.requestAnimationFrame ? self.requestAnimationFrame(frame) : setTimeout(() => frame(performance.now()), 16);
}

function cancel() {
  if (frameId === null) return;
  if (self.cancelAnimationFrame) self.cancelAnimationFrame(frameId);
  else clearTimeout(frameId);
  frameId = null;
}

function frame(now) {
  frameId = null;
  if (!view.running) return;
  schedule();
  const interval = frameInterval();
  if (now < frameDue - FRAME_SLACK_MS) return;
  if (lastFrame) intervals.push(now - lastFrame);
  lastFrame = now;
  frameDue = now - frameDue > interval ? now + interval : frameDue + interval;
  try {
    const dt = lastStep && !controls.paused ? Math.min(0.1, (now - lastStep) / 1000) * controls.speed : 0;
    lastStep = now;
    advance(dt);
    const began = performance.now();
    draw();
    const spent = performance.now() - began;
    frameTimes.push(spent);
    drawCost = drawCost ? drawCost * 0.9 + spent * 0.1 : spent;
    report(now);
    watch(now);
  } catch (error) {
    fail(error);
  }
}

function start() {
  if (view.reducedMotion || !view.canvas || !cycle) return paintStill();
  if (view.running) return;
  view.running = true;
  lastStep = 0;
  lastFrame = 0;
  frameDue = 0;
  schedule();
}

function stop() {
  view.running = false;
  cancel();
}

function paintStill() {
  if (!view.canvas || !cycle) return;
  try {
    draw();
  } catch (error) {
    fail(error);
  }
}

function sizeCanvas() {
  view.canvas.width = Math.max(1, Math.round(view.width * view.ratio));
  view.canvas.height = Math.max(1, Math.round(view.height * view.ratio));
}

function startingEntry(samePlace, saved) {
  const kept = samePlace ? snapshot() : null;
  if (!view.pinned) return kept ?? saved ?? { scene: "coast" };
  if (kept) return kept;
  if (saved?.scene === view.pinned) return { ...saved, remaining: null };
  return { scene: view.pinned };
}

function attach(message) {
  const pinned = message.pinned ?? null;
  const samePlace = Boolean(cycle) && view.pinned === pinned;
  const sameView =
    samePlace &&
    stage &&
    Math.abs(stage.clientWidth - message.width) < 1 &&
    Math.abs(stage.clientHeight - message.height) < 1 &&
    stage.dpr === message.ratio &&
    view.reducedMotion === message.reducedMotion;
  const recent = view.detachedAt && performance.now() - view.detachedAt < RESUME_MS;
  stop();
  if (message.unaccelerated) contextOptions = { willReadFrequently: true };
  Object.assign(view, {
    canvas: message.canvas,
    context: message.canvas.getContext("2d"),
    token: message.token,
    width: message.width,
    height: message.height,
    ratio: message.ratio,
    reducedMotion: message.reducedMotion,
    detachedAt: 0,
    pinned,
    calm: false,
    private: Boolean(message.private),
  });
  applyPace(message.pace);
  sizeCanvas();
  if (!samePlace) Object.assign(text, { rects: new Float32Array(0), chrome: new Float32Array(0), baseScroll: 0, scroll: 0 });
  maskDirty = true;
  if (!(sameView && recent)) {
    const entry = startingEntry(samePlace, message.saved);
    if (message.saved?.seed && !samePlace) seed = message.saved.seed;
    build(entry, !view.reducedMotion);
  }
  postMessage({ type: "attached", token: view.token, resumed: Boolean(sameView && recent) });
  if (message.active) start();
  else paintStill();
}

function resize(message) {
  if (message.token !== view.token || !view.canvas) return;
  const entry = snapshot();
  Object.assign(view, { width: message.width, height: message.height, ratio: message.ratio });
  sizeCanvas();
  build(entry, false);
  if (view.running) return;
  paintStill();
}

function detach(message) {
  if (message.token !== view.token) return;
  stop();
  view.canvas = null;
  view.context = null;
  view.detachedAt = performance.now();
  postMessage({ type: "report", token: message.token, state: view.private ? null : snapshot(), stats: null });
}

function setText(message) {
  if (message.token !== view.token) return;
  if (message.rects) {
    text.rects = message.rects;
    text.baseScroll = message.scroll;
  }
  if (message.chrome) text.chrome = message.chrome;
  text.scroll = message.scroll;
  maskDirty = true;
  if (!view.running) paintStill();
}

function applyPace(id) {
  const next = PACES[id] ?? PACES.steady;
  if (cycle && !cycle.change && next !== pace) cycle.due = cycle.elapsed + Math.max(0, cycle.due - cycle.elapsed) * (next.hold / pace.hold);
  pace = next;
  controls.speed = next.speed;
}

function setPace(message) {
  if (message.token !== view.token) return;
  applyPace(message.pace);
}

function setCalm(message) {
  if (message.token !== view.token) return;
  view.calm = Boolean(message.calm);
}

function setActive(message) {
  if (message.token !== view.token) return;
  if (message.active) start();
  else stop();
}

function inkShare() {
  const width = 160, height = Math.round((160 * view.height) / view.width);
  const probe = new OffscreenCanvas(width, height), ctx = probe.getContext("2d");
  ctx.drawImage(view.canvas, 0, 0, width, height);
  const data = ctx.getImageData(0, 0, width, height).data;
  let inked = 0;
  for (let i = 3; i < data.length; i += 4) if (data[i] > 2) inked++;
  return inked / (width * height);
}

function rehearse(message) {
  if (message.token !== view.token || !cycle) return;
  if (message.jump) cycle.jump(message.jump.scene, message.jump.variant, message.jump.stage, Boolean(message.jump.opening));
  if (message.next) cycle.next();
  advance(message.advance ?? 0);
  paintStill();
  const status = cycle.status();
  const ink = message.ink ? inkShare() : null;
  postMessage({ type: "rehearsed", token: view.token, status: { scene: status.scene, changing: status.changing && { ...status.changing, duration: cycle.change.duration, elapsed: cycle.change.elapsed }, nextIn: status.nextIn, ink, errors: cycle.errors.slice(-3).map(String) } });
}

function steer(message) {
  if (message.token !== view.token || !cycle) return;
  if (message.speed) controls.speed = message.speed;
  if (message.paused != null) controls.paused = message.paused;
  if (message.watching != null) controls.watching = message.watching;
  if (message.fps) controls.fps = message.fps;
  if (message.busyFps) controls.busyFps = message.busyFps;
  if (message.ratio && message.ratio !== view.ratio && view.canvas) {
    view.ratio = message.ratio;
    sizeCanvas();
    build(snapshot(), false);
  }
  if (message.jump) cycle.jump(message.jump.scene, message.jump.variant, message.jump.stage, Boolean(message.jump.opening));
  if (message.next) cycle.next();
  if (message.jump || message.next) paintStill();
  const catalog = [...NoteScenes.scenes.values()].map(scene => ({ id: scene.id, variants: scene.variants, stages: scene.stages }));
  postMessage({ type: "watch", token: view.token, status: watchStatus(), catalog });
}

const handlers = { attach, resize, detach, text: setText, active: setActive, calm: setCalm, pace: setPace, rehearse, steer };

self.onmessage = event => {
  try {
    handlers[event.data.type]?.(event.data);
  } catch (error) {
    fail(error);
  }
};

postMessage({ type: "ready", seed });
