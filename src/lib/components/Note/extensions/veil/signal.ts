import {
  effectPageActive,
  effectPageVisible,
  observeEffectActivity,
} from "../../../../motion/activity";
import { grainTile } from "./noise";
import {
  buildRegions,
  inflate,
  right,
  bottom,
  settleStep,
  takeTouching,
  viewWindow,
  type Piece,
  type Rect,
  type Region,
} from "./regions";

const SCALE = 0.5;
const MAX_EDGE = 4096;
const MAX_PIXELS = 4_000_000;
const MIN_EDGE = 1.5;
const FRAME_MS = 1000 / 24;
const OFFSETS = Array.from({ length: 32 }, (_, index) => ({
  x: (index * 37) % 96,
  y: (index * 61) % 96,
}));

interface Probe {
  element: HTMLElement;
  rects: Rect[];
}

interface SignalRoot {
  host: HTMLElement;
  mount: HTMLElement;
  outside: boolean;
  canvas: HTMLCanvasElement | null;
  context: CanvasRenderingContext2D | null;
  regions: Region[];
  observed: Set<HTMLElement>;
  resizeObserver: ResizeObserver | null;
  mutationObserver: MutationObserver | null;
  intersectionObserver: IntersectionObserver | null;
  pattern: CanvasPattern | null;
  width: number;
  height: number;
  scale: number;
  shown: boolean;
  needsMeasure: boolean;
  geometry: string;
  settlePasses: number;
  destroyed: boolean;
  draws: number;
  measures: number;
  dirty: Rect | null;
  probes: Probe[];
  driftFrame: number;
  driftEvery: number;
  onScreen: boolean;
  placement: { left: number; top: number } | null;
}

export interface SignalLayer {
  update: (signature?: unknown) => void;
  destroy: () => void;
}

const roots = new Set<SignalRoot>();
let frameRequest: number | null = null;
let frameTimer: ReturnType<typeof setTimeout> | null = null;
let motionQuery: MediaQueryList | null = null;
let globalFrames = 0;
let stopActivity: (() => void) | null = null;

function reducedMotion(): boolean {
  return motionQuery?.matches ?? false;
}

function stopSchedule() {
  if (frameRequest !== null) cancelAnimationFrame(frameRequest);
  if (frameTimer !== null) clearTimeout(frameTimer);
  frameRequest = null;
  frameTimer = null;
}

function visibleRoots(): SignalRoot[] {
  return [...roots].filter(
    root =>
      !root.destroyed &&
      root.shown &&
      root.host.isConnected &&
      (root.needsMeasure || root.regions.length > 0),
  );
}

function queueDraw(immediate = false) {
  if (!effectPageVisible() || roots.size === 0) return;
  if (!immediate && !effectPageActive()) return;
  if (frameRequest !== null || frameTimer !== null) return;
  if (immediate || reducedMotion()) {
    frameRequest = requestAnimationFrame(draw);
    return;
  }
  frameTimer = setTimeout(() => {
    frameTimer = null;
    frameRequest = requestAnimationFrame(draw);
  }, FRAME_MS);
}

function attachCanvas(root: SignalRoot) {
  if (!root.canvas) {
    const canvas = document.createElement("canvas");
    canvas.className = "nk-veil-signal";
    canvas.setAttribute("aria-hidden", "true");
    canvas.dataset.veilCanvas = "signal";
    root.canvas = canvas;
    root.context = canvas.getContext("2d", { alpha: true });
    root.pattern = root.context?.createPattern(grainTile(), "repeat") ?? null;
  }
  if (root.canvas.parentElement !== root.mount) root.mount.prepend(root.canvas);
  return root.canvas;
}

function releaseCanvas(root: SignalRoot) {
  if (!root.canvas) return;
  root.canvas.width = 1;
  root.canvas.height = 1;
  root.canvas.remove();
  root.canvas = null;
  root.context = null;
  root.pattern = null;
  root.dirty = null;
}

function runRects(element: HTMLElement | Range): DOMRect[] {
  return [...element.getClientRects()].filter(
    rect => rect.width > MIN_EDGE && rect.height > MIN_EDGE,
  );
}

function* wordRunsOutward(
  host: HTMLElement,
  decoy: HTMLElement,
  origin: DOMRect,
  forward: boolean,
): Generator<Rect> {
  const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT);
  walker.currentNode = decoy;
  const step = () => (forward ? walker.nextNode() : walker.previousNode());
  for (let node = step(); node; node = step()) {
    if (node.parentElement?.closest(".nk-veil-hidden, .nk-veil-decoy"))
      continue;
    const words = [...(node.textContent ?? "").matchAll(/\S+/g)];
    if (!forward) words.reverse();
    const range = document.createRange();
    for (const word of words) {
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].length);
      for (const rect of runRects(range)) {
        yield inflate(
          {
            left: rect.left - origin.left + host.scrollLeft,
            top: rect.top - origin.top + host.scrollTop,
            width: rect.width,
            height: rect.height,
          },
          0.5,
          0.5,
        );
      }
    }
    range.detach();
  }
}

function unveiledRects(
  host: HTMLElement,
  origin: DOMRect,
  decoys: ReadonlySet<HTMLElement>,
  pieces: Piece[],
): Rect[] {
  const piecesById = new Map<string, Piece[]>();
  for (const piece of pieces) {
    piecesById.set(piece.id, [...(piecesById.get(piece.id) ?? []), piece]);
  }
  const rects: Rect[] = [];
  for (const decoy of decoys) {
    const own = piecesById.get(decoy.dataset.veil ?? "") ?? [];
    for (const forward of [false, true]) {
      rects.push(
        ...takeTouching(wordRunsOutward(host, decoy, origin, forward), own),
      );
    }
  }
  return rects;
}

const FOLLOWING = 4;
const MAX_PROBES = 64;
const DRIFT = 0.75;
const DRIFT_FAST_FRAMES = 3;
const DRIFT_IDLE_FRAMES = 48;
const BLOCK_SELECTOR = "p, h1, h2, h3, h4, h5, h6, pre, td, th, li";

function blockBounds(
  element: HTMLElement,
  host: HTMLElement,
  origin: DOMRect,
): { start: number; edge: number } | null {
  const block = element.closest<HTMLElement>(BLOCK_SELECTOR);
  if (!block || !host.contains(block)) return null;
  const box = block.getBoundingClientRect();
  const style = getComputedStyle(block);
  const inset = (side: "Left" | "Right") =>
    (parseFloat(style[`padding${side}`]) || 0) +
    (parseFloat(style[`border${side}Width`]) || 0);
  return {
    start: box.left + inset("Left") - origin.left + host.scrollLeft,
    edge: box.right - inset("Right") - origin.left + host.scrollLeft,
  };
}

function hasTextBetween(
  host: HTMLElement,
  from: HTMLElement,
  to: HTMLElement,
): boolean {
  const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT);
  walker.currentNode = from;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (to.compareDocumentPosition(node) & FOLLOWING) return false;
    if (node.parentElement?.closest(".nk-veil-hidden, .nk-veil-decoy"))
      continue;
    if (/\S/.test(node.textContent ?? "")) return true;
  }
  return false;
}

function localRects(
  element: HTMLElement,
  host: HTMLElement,
  origin: DOMRect,
): Rect[] {
  return runRects(element).map(rect => ({
    left: rect.left - origin.left + host.scrollLeft,
    top: rect.top - origin.top + host.scrollTop,
    width: rect.width,
    height: rect.height,
  }));
}

function probesOf(
  host: HTMLElement,
  origin: DOMRect,
  decoys: HTMLElement[],
): Probe[] {
  // beyond MAX_PROBES veils only an even sample is watched for drift
  const count = Math.min(MAX_PROBES, decoys.length);
  const picked = new Set<HTMLElement>();
  for (let index = 0; index < count; index += 1) {
    picked.add(
      decoys[
        Math.round((index * (decoys.length - 1)) / Math.max(1, count - 1))
      ],
    );
  }
  return [...picked].map(element => ({
    element,
    rects: localRects(element, host, origin),
  }));
}

function close(a: Rect, b: Rect): boolean {
  return (
    Math.abs(a.left - b.left) <= DRIFT &&
    Math.abs(a.top - b.top) <= DRIFT &&
    Math.abs(a.width - b.width) <= DRIFT &&
    Math.abs(a.height - b.height) <= DRIFT
  );
}

function drifted(root: SignalRoot): boolean {
  if (root.probes.length === 0) return false;
  const { host } = root;
  if (
    root.outside &&
    root.placement &&
    (host.offsetLeft !== root.placement.left ||
      host.offsetTop !== root.placement.top)
  ) {
    return true;
  }
  if (
    Math.max(1, host.clientWidth, host.scrollWidth) !== root.width ||
    Math.max(1, host.clientHeight, host.scrollHeight) !== root.height
  ) {
    return true;
  }
  const origin = host.getBoundingClientRect();
  return root.probes.some(probe => {
    const now = localRects(probe.element, host, origin);
    return (
      now.length !== probe.rects.length ||
      now.some((rect, index) => !close(rect, probe.rects[index]))
    );
  });
}

function measure(root: SignalRoot) {
  const { host } = root;
  const origin = host.getBoundingClientRect();
  const counters = new Map<string, number>();
  const pieces: Piece[] = [];
  const decoys = new Set(
    host.querySelectorAll<HTMLElement>(".nk-veil-decoy[data-veil]"),
  );
  const lastOfId = new Map<string, { element: HTMLElement; run: number }>();
  for (const element of decoys) {
    const id = element.dataset.veil;
    if (!id) continue;
    const bounds = blockBounds(element, host, origin);
    const before = lastOfId.get(id);
    const run = before
      ? before.run + (hasTextBetween(host, before.element, element) ? 1 : 0)
      : 0;
    lastOfId.set(id, { element, run });
    for (const rect of runRects(element)) {
      const seq = counters.get(id) ?? 0;
      counters.set(id, seq + 1);
      pieces.push({
        ...inflate({
          left: rect.left - origin.left + host.scrollLeft,
          top: rect.top - origin.top + host.scrollTop,
          width: rect.width,
          height: rect.height,
        }),
        id,
        seq,
        block: false,
        run,
        ...bounds,
      });
    }
  }
  root.measures += 1;
  root.probes = probesOf(host, origin, [...decoys]);
  const uncovered =
    pieces.length > 0 ? unveiledRects(host, origin, decoys, pieces) : [];
  root.regions = buildRegions(pieces, uncovered);
  root.width = Math.max(1, host.clientWidth, host.scrollWidth);
  root.height = Math.max(1, host.clientHeight, host.scrollHeight);
  root.scale = Math.min(
    SCALE,
    MAX_EDGE / root.width,
    MAX_EDGE / root.height,
    Math.sqrt(MAX_PIXELS / (root.width * root.height)),
  );
  const width = Math.max(1, Math.round(root.width * root.scale));
  const height = Math.max(1, Math.round(root.height * root.scale));
  if (root.regions.length > 0) {
    const canvas = attachCanvas(root);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
      root.pattern = root.context?.createPattern(grainTile(), "repeat") ?? null;
      root.dirty = null;
    }
    if (canvas.style.width !== `${root.width}px`)
      canvas.style.width = `${root.width}px`;
    if (canvas.style.height !== `${root.height}px`)
      canvas.style.height = `${root.height}px`;
    if (root.outside) {
      root.placement = { left: host.offsetLeft, top: host.offsetTop };
      if (canvas.style.left !== `${root.placement.left}px`)
        canvas.style.left = `${root.placement.left}px`;
      if (canvas.style.top !== `${root.placement.top}px`)
        canvas.style.top = `${root.placement.top}px`;
    }
    root.context?.setTransform(root.scale, 0, 0, root.scale, 0, 0);
    canvas.dataset.veilRegions = String(root.regions.length);
    canvas.dataset.veilPieces = String(pieces.length);
    canvas.dataset.veilScale = root.scale.toFixed(4);
    canvas.dataset.veilMeasures = String(root.measures);
  } else {
    releaseCanvas(root);
  }
  const geometry = JSON.stringify(
    root.regions.map(region => ({
      key: region.key,
      ids: region.ids,
      lines: region.lines,
    })),
  );
  if (root.canvas) root.canvas.dataset.veilGeometry = geometry;
  for (const element of root.observed) {
    if (!decoys.has(element) && element !== host) {
      root.resizeObserver?.unobserve(element);
      root.observed.delete(element);
    }
  }
  for (const element of decoys) {
    if (!root.observed.has(element)) {
      root.resizeObserver?.observe(element);
      root.observed.add(element);
    }
  }
  const settle = settleStep(geometry !== root.geometry, root.settlePasses);
  root.geometry = geometry;
  root.settlePasses = settle.passes;
  root.needsMeasure = settle.remeasure;
}

function wake(root: SignalRoot) {
  root.driftFrame = -Infinity;
  root.driftEvery = DRIFT_FAST_FRAMES;
  root.onScreen = true;
}

function requestMeasure(root: SignalRoot) {
  root.needsMeasure = true;
  root.settlePasses = 0;
  wake(root);
}

function checkDrift(root: SignalRoot) {
  if (root.needsMeasure || !root.onScreen) return;
  if (globalFrames - root.driftFrame < root.driftEvery) return;
  root.driftFrame = globalFrames;
  if (drifted(root)) requestMeasure(root);
  else root.driftEvery = Math.min(DRIFT_IDLE_FRAMES, root.driftEvery * 2);
}

function visibleRect(root: SignalRoot, reach?: number): Rect {
  const { host } = root;
  const origin = host.getBoundingClientRect();
  return viewWindow({
    origin,
    scroll: { left: host.scrollLeft, top: host.scrollTop },
    viewport: { width: window.innerWidth, height: window.innerHeight },
    size: { width: root.width, height: root.height },
    reach,
  });
}

function intersects(a: Rect, b: Rect): boolean {
  return (
    right(a) >= b.left &&
    a.left <= right(b) &&
    bottom(a) >= b.top &&
    a.top <= bottom(b)
  );
}

function clear(root: SignalRoot, rect: Rect | null) {
  if (!rect || rect.width <= 0 || rect.height <= 0) return;
  root.context?.clearRect(
    rect.left - 2,
    rect.top - 2,
    rect.width + 4,
    rect.height + 4,
  );
}

function drawRoot(root: SignalRoot) {
  const canvas = root.canvas;
  if (!canvas || !root.context || !root.pattern || !effectPageVisible()) return;
  const visible = visibleRect(root);
  clear(root, root.dirty);
  clear(root, visible);
  root.dirty = visible;
  const strict = visibleRect(root, 0);
  root.onScreen = false;
  const frame = reducedMotion() ? 0 : globalFrames;
  let visibleRegions = 0;
  for (const region of root.regions) {
    if (!intersects(region.bounds, visible)) continue;
    visibleRegions += 1;
    if (intersects(region.bounds, strict)) root.onScreen = true;
    let seed = 0;
    for (const char of region.key)
      seed = (seed * 31 + char.charCodeAt(0)) >>> 0;
    const offset = OFFSETS[(frame + seed) % OFFSETS.length];
    root.context.save();
    root.context.translate(offset.x, offset.y);
    root.context.fillStyle = root.pattern;
    for (const line of region.lines) {
      if (intersects(line, visible))
        root.context.fillRect(
          line.left - offset.x,
          line.top - offset.y,
          line.width,
          line.height,
        );
    }
    root.context.restore();
  }
  root.draws += 1;
  canvas.dataset.veilDraws = String(root.draws);
  canvas.dataset.veilVisibleRegions = String(visibleRegions);
  canvas.dataset.veilReduced = String(reducedMotion());
}

function draw() {
  frameRequest = null;
  if (!effectPageVisible()) return;
  globalFrames += 1;
  for (const root of visibleRoots()) {
    checkDrift(root);
    if (root.needsMeasure) measure(root);
    drawRoot(root);
  }
  const active = visibleRoots();
  const settling = active.some(root => root.needsMeasure);
  const animating = active.some(root => root.onScreen);
  if (settling || (!reducedMotion() && animating))
    queueDraw(settling && !effectPageActive());
}

function wakeAll() {
  for (const root of roots) wake(root);
}

function onVisibilityChange() {
  wakeAll();
  if (!effectPageActive()) stopSchedule();
  else queueDraw(true);
}

function onMotionChange() {
  stopSchedule();
  queueDraw(true);
}

function onWake() {
  wakeAll();
  queueDraw(!effectPageActive());
}

function onResize() {
  for (const root of roots) requestMeasure(root);
  queueDraw(true);
}

function ensureGlobal() {
  if (motionQuery) return;
  motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  motionQuery.addEventListener("change", onMotionChange);
  stopActivity = observeEffectActivity(onVisibilityChange);
  window.addEventListener("scroll", onWake, true);
  window.addEventListener("focus", onWake);
  document.addEventListener("focusin", onWake);
  window.addEventListener("resize", onResize);
  window.visualViewport?.addEventListener("resize", onResize);
}

function removeGlobal() {
  stopSchedule();
  motionQuery?.removeEventListener("change", onMotionChange);
  motionQuery = null;
  stopActivity?.();
  stopActivity = null;
  window.removeEventListener("scroll", onWake, true);
  window.removeEventListener("focus", onWake);
  document.removeEventListener("focusin", onWake);
  window.removeEventListener("resize", onResize);
  window.visualViewport?.removeEventListener("resize", onResize);
}

export function createSignalLayer(
  host: HTMLElement,
  outside = false,
): SignalLayer {
  ensureGlobal();
  const mount = outside ? (host.parentElement ?? host) : host;
  const root: SignalRoot = {
    host,
    mount,
    outside,
    canvas: null,
    context: null,
    regions: [],
    observed: new Set([host]),
    resizeObserver: null,
    mutationObserver: null,
    intersectionObserver: null,
    pattern: null,
    width: 1,
    height: 1,
    scale: SCALE,
    shown: true,
    needsMeasure: true,
    geometry: "",
    settlePasses: 0,
    destroyed: false,
    draws: 0,
    measures: 0,
    dirty: null,
    probes: [],
    driftFrame: -Infinity,
    driftEvery: DRIFT_FAST_FRAMES,
    onScreen: true,
    placement: null,
  };
  mount.classList.add("nk-veil-signal-host");
  if (typeof ResizeObserver !== "undefined") {
    root.resizeObserver = new ResizeObserver(() => {
      requestMeasure(root);
      queueDraw(true);
    });
    root.resizeObserver.observe(host);
    if (mount !== host) root.resizeObserver.observe(mount);
  }
  if (typeof MutationObserver !== "undefined") {
    root.mutationObserver = new MutationObserver(() => {
      requestMeasure(root);
      queueDraw(true);
    });
    root.mutationObserver.observe(host, {
      attributes: true,
      attributeFilter: ["class", "style"],
      childList: true,
      subtree: true,
    });
  }
  if (typeof IntersectionObserver !== "undefined") {
    root.intersectionObserver = new IntersectionObserver(
      entries => {
        root.shown = entries[0]?.isIntersecting ?? true;
        if (root.shown) {
          requestMeasure(root);
          queueDraw(true);
        }
      },
      { rootMargin: "96px" },
    );
    root.intersectionObserver.observe(host);
  }
  roots.add(root);
  void document.fonts.ready.then(() => {
    if (root.destroyed) return;
    requestMeasure(root);
    queueDraw(true);
  });
  queueDraw(true);
  return {
    update() {
      if (root.destroyed) return;
      requestMeasure(root);
      queueDraw(true);
    },
    destroy() {
      if (root.destroyed) return;
      root.destroyed = true;
      roots.delete(root);
      root.resizeObserver?.disconnect();
      root.mutationObserver?.disconnect();
      root.intersectionObserver?.disconnect();
      root.observed.clear();
      root.regions = [];
      releaseCanvas(root);
      mount.classList.remove("nk-veil-signal-host");
      if (roots.size === 0) removeGlobal();
    },
  };
}

export function trackDecoysIn(
  host: HTMLElement,
  _signature?: unknown,
): SignalLayer {
  return createSignalLayer(host);
}

export function signalStats() {
  return {
    roots: roots.size,
    activeRoots: visibleRoots().length,
    regions: [...roots].reduce((sum, root) => sum + root.regions.length, 0),
    scheduled: frameRequest !== null || frameTimer !== null,
    frames: globalFrames,
  };
}
