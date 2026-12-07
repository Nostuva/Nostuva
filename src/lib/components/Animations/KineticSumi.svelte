<script lang="ts">
  import type p5 from "p5";
  import type {
    KineticSumiController,
    KineticSumiParams,
  } from "./kineticSumiState.svelte";

  interface Props {
    controller: KineticSumiController;
    presentation?: "panel" | "background";
  }

  interface SketchApi {
    sync(params: KineticSumiParams, paused: boolean): void;
    clear(): void;
    reset(): void;
    dispose(): void;
  }

  interface InkRgb {
    r: number;
    g: number;
    b: number;
  }

  interface StrokePoint {
    x: number;
    y: number;
    hw: number;
  }

  interface InkStroke {
    pts: StrokePoint[];
    maxHw: number;
    done: boolean;
    settledAt: number;
    lifetime: number;
    alpha: number;
    forcedFadeAt: number;
  }

  interface RivuletPoint {
    x: number;
    y: number;
    hw: number;
  }

  interface InkRivulet {
    x: number;
    y: number;
    vx: number;
    vy: number;
    gravity: number;
    maxFall: number;
    headHw: number;
    threadHw: number;
    trail: RivuletPoint[];
    alpha: number;
    bornAt: number;
    lifetime: number;
    wobbleSeed: number;
    wobbleAmp: number;
    inkBudget: number;
    traveled: number;
    stepAcc: number;
    done: boolean;
    settleAt: number;
  }

  interface InkBlob {
    x: number;
    y: number;
    radiusX: number;
    radiusY: number;
    maxRadiusX: number;
    maxRadiusY: number;
    angle: number;
    alpha: number;
    bornAt: number;
    lifetime: number;
    shapeSeed: number;
    highlightOffsetX: number;
    highlightOffsetY: number;
    highlightRadius: number;
    highlightStrength: number;
  }

  interface InkSplatter {
    x: number;
    y: number;
    radiusX: number;
    radiusY: number;
    angle: number;
    alpha: number;
    bornAt: number;
    lifetime: number;
    shapeSeed: number;
    tailLength: number;
    waist: number;
  }

  class InkFilament {
    x: number;
    y: number;
    lastX: number;
    lastY: number;
    heading: number;
    speed: number;
    baseWidth: number;
    life: number;
    age = 0;
    depth: number;
    alive = true;
    branchCooldown: number;
    wanderSeed: number;
    speedSeed: number;
    widthSeed: number;
    impulse = 0;
    lengthBudget: number;
    traveled = 0;
    poolTriggerDist: number;
    pooling = false;
    poolAge = 0;
    poolDuration = 0;
    poolBlob: InkBlob | null = null;
    stroke: InkStroke | null = null;
    willDrip: boolean;
    strokeStepAcc = 0;
    maneuverTimer = 0;
    maneuverDuration = 1;
    maneuverSign = 1;
    maneuverTurn = 0;
    maneuverSpeedMul = 1;
    currentSpeedMul = 1;
    nibAngle: number;
    thinRatio: number;

    constructor(
      p: p5,
      params: KineticSumiParams,
      x: number,
      y: number,
      heading: number,
      depth = 0,
    ) {
      this.x = x;
      this.y = y;
      this.lastX = x;
      this.lastY = y;
      this.heading = heading;
      this.depth = depth;
      this.speed = params.travelSpeed * p.random(0.55, 1.55);
      this.baseWidth = params.inkWeight * p.random(1.6, 3.4);
      this.lengthBudget = pickPathLength(p);
      // Frame cap is only a safety net; the path ends on its length budget.
      this.life = p.floor(params.lineLifetime * p.random(1.6, 3.2));
      this.branchCooldown = p.floor(p.random(28, 86));
      this.wanderSeed = p.random(10000);
      this.speedSeed = p.random(10000);
      this.widthSeed = p.random(10000);
      this.poolTriggerDist = this.lengthBudget * p.random(0.55, 0.96);
      this.maneuverSign = p.random() < 0.5 ? -1 : 1;
      this.nibAngle = -Math.PI / 4 + p.random(-0.45, 0.45);
      this.thinRatio = p.random(0.06, 0.18);
      this.willDrip = p.random() < 0.4;
    }
  }

  // Deliberate, wide spread of path lengths: many short flicks, fewer long
  // sweeping strokes, so the canvas reads as varied handwriting.
  function pickPathLength(p: p5): number {
    const r = p.random();
    if (r < 0.34) return p.random(50, 170);
    if (r < 0.7) return p.random(170, 430);
    if (r < 0.92) return p.random(430, 760);
    return p.random(760, 1200);
  }

  let { controller, presentation = "panel" }: Props = $props();

  let container: HTMLDivElement;
  let sketchApi: SketchApi | null = null;
  let isSceneReady = $state(false);
  let lastClearRevision = 0;
  let lastResetRevision = 0;

  const PANEL_CANVAS_WIDTH = 900;
  const PANEL_CANVAS_HEIGHT = 1200;
  const MAX_FILAMENTS = 50;
  const MAX_BRANCH_DEPTH = 3;
  const BRANCH_COOLDOWN_FRAMES = 48;
  const MAX_STROKES = 130;
  const FORCED_FADE_FRAMES = 46;
  const MAX_STROKE_POINTS = 180;
  const MIN_STROKE_STEP = 3.5;
  const MAX_BLOBS = 72;
  const MAX_SPLATTERS = 260;
  const MAX_RIVULETS = 70;
  const MAX_RIVULET_POINTS = 46;
  const RIVULET_STEP = 4;
  const MAX_RENDER_PIXEL_DENSITY = 3;
  const BACKGROUND_RENDER_SCALE = 0.5;
  const BACKGROUND_SAMPLE_STEP = 2;

  $effect(() => {
    const target = container;
    if (!target) return;

    isSceneReady = false;
    let instance: p5 | null = null;
    let disposed = false;
    let idleCallbackId: number | null = null;
    let fallbackTimeoutId: ReturnType<typeof setTimeout> | null = null;
    let animationFrameId: number | null = null;

    async function mountSketch() {
      const p5Module = await import("p5");
      if (disposed) return;

      instance = new p5Module.default(createSketch(), target);
    }

    function runDeferredMount() {
      const requestIdleCallback = (
        window as {
          requestIdleCallback?: typeof window.requestIdleCallback;
        }
      ).requestIdleCallback;

      if (requestIdleCallback) {
        idleCallbackId = requestIdleCallback.call(
          window,
          function handleIdleMount() {
            idleCallbackId = null;
            void mountSketch();
          },
          { timeout: 900 },
        );
        return;
      }

      fallbackTimeoutId = globalThis.setTimeout(function handleFallbackMount() {
        fallbackTimeoutId = null;
        void mountSketch();
      }, 90);
    }

    animationFrameId = window.requestAnimationFrame(function afterFirstPaint() {
      animationFrameId = null;
      runDeferredMount();
    });

    return () => {
      disposed = true;
      isSceneReady = false;
      if (animationFrameId !== null) {
        window.cancelAnimationFrame(animationFrameId);
      }
      const cancelIdleCallback = (
        window as {
          cancelIdleCallback?: typeof window.cancelIdleCallback;
        }
      ).cancelIdleCallback;
      if (idleCallbackId !== null && cancelIdleCallback) {
        cancelIdleCallback.call(window, idleCallbackId);
      }
      if (fallbackTimeoutId !== null) {
        globalThis.clearTimeout(fallbackTimeoutId);
      }
      sketchApi?.dispose();
      sketchApi = null;
      instance?.remove();
    };
  });

  $effect(() => {
    const params = { ...controller.params };
    sketchApi?.sync(params, controller.paused);
  });

  $effect(() => {
    if (controller.clearRevision === lastClearRevision) return;
    lastClearRevision = controller.clearRevision;
    sketchApi?.clear();
  });

  $effect(() => {
    if (controller.resetRevision === lastResetRevision) return;
    lastResetRevision = controller.resetRevision;
    sketchApi?.reset();
  });

  function createSketch() {
    return function sketch(p: p5) {
      let params = { ...controller.params };
      let filaments: InkFilament[] = [];
      let strokes: InkStroke[] = [];
      let blobs: InkBlob[] = [];
      let splatters: InkSplatter[] = [];
      let rivulets: InkRivulet[] = [];
      let inkLayer: p5.Graphics | null = null;
      let bgLayer: p5.Graphics | null = null;
      let paused = controller.paused;
      let spawnAccumulator = 0;
      let splashAccumulator = 0;
      let inkRgb: InkRgb = { r: 10, g: 10, b: 10 };
      let pendingReset = false;
      let pendingClear = false;
      let reducedMotion = false;
      let staticFrame = 0;
      let renderPixelDensity = 1;
      let backgroundRenderToken = 0;
      let backgroundRenderFrameId: number | null = null;
      let isBackgroundRendered = false;

      p.setup = function setup() {
        const { width, height } = getCanvasSize();
        renderPixelDensity = getRenderPixelDensity();
        p.pixelDensity(renderPixelDensity);
        const canvas = p.createCanvas(width, height);
        canvas.parent(container);
        p.smooth();
        configureCanvasSmoothing(p);
        initializeSystem();
        sketchApi = {
          sync,
          clear: clearInkLayer,
          reset: initializeSystem,
          dispose: cancelBackgroundRender,
        };

        if (pendingReset) {
          pendingReset = false;
          initializeSystem();
        }
        if (pendingClear) {
          pendingClear = false;
          clearInkLayer();
        }
      };

      p.draw = function draw() {
        if (!inkLayer || !bgLayer) return;

        const frame = reducedMotion ? staticFrame : p.frameCount;
        if (!paused && !reducedMotion) {
          spawnFilaments(frame);
          spawnSplashes(frame);
          updateFilaments(frame);
          updateRivulets(frame);
        }

        if (!reducedMotion) {
          cullExpiredMarks(frame);
        }

        inkLayer.clear();
        drawInkMarks(inkLayer, frame);
        p.image(bgLayer, 0, 0, p.width, p.height);
        p.image(inkLayer, 0, 0);
        markSceneReady();
      };

      p.windowResized = function windowResized() {
        if (presentation !== "background") return;

        const { width, height } = getCanvasSize();
        renderPixelDensity = getRenderPixelDensity();
        p.pixelDensity(renderPixelDensity);
        p.resizeCanvas(width, height);
        configureCanvasSmoothing(p);
        initializeSystem();
      };

      function sync(nextParams: KineticSumiParams, nextPaused: boolean) {
        const shouldReset =
          nextParams.seed !== params.seed ||
          nextParams.colorHighlight !== params.colorHighlight ||
          nextParams.colorShadow !== params.colorShadow ||
          nextParams.vignetteStrength !== params.vignetteStrength ||
          nextParams.lightPoolStrength !== params.lightPoolStrength ||
          (reducedMotion && shouldRebuildStatic(nextParams, params));
        const shouldCacheInk = nextParams.colorInk !== params.colorInk;

        params = { ...nextParams };
        paused = nextPaused;

        if (!inkLayer || !bgLayer) {
          pendingReset ||= shouldReset;
          return;
        }

        if (shouldReset) {
          initializeSystem();
        } else if (shouldCacheInk) {
          cacheInkRgb();
        }
      }

      function initializeSystem() {
        isBackgroundRendered = false;
        p.randomSeed(params.seed);
        p.noiseSeed(params.seed);
        filaments = [];
        strokes = [];
        blobs = [];
        splatters = [];
        rivulets = [];
        spawnAccumulator = 0;
        splashAccumulator = 0;
        reducedMotion = window.matchMedia(
          "(prefers-reduced-motion: reduce)",
        ).matches;

        inkLayer = p.createGraphics(p.width, p.height);
        inkLayer.pixelDensity(renderPixelDensity);
        configureCanvasSmoothing(inkLayer);
        inkLayer.clear();

        const backgroundWidth = Math.max(
          1,
          Math.floor(p.width * BACKGROUND_RENDER_SCALE),
        );
        const backgroundHeight = Math.max(
          1,
          Math.floor(p.height * BACKGROUND_RENDER_SCALE),
        );
        bgLayer = p.createGraphics(backgroundWidth, backgroundHeight);
        bgLayer.pixelDensity(renderPixelDensity);
        configureCanvasSmoothing(bgLayer);
        paintBackgroundFallback(bgLayer);
        scheduleBackgroundRender(bgLayer);
        cacheInkRgb();

        p.randomSeed(params.seed + 101);
        p.noiseSeed(params.seed + 101);
        if (reducedMotion) {
          buildStaticComposition();
        }
      }

      function markSceneReady() {
        if (isSceneReady || !isBackgroundRendered) return;

        isSceneReady = true;
      }

      function clearInkLayer() {
        if (!inkLayer) {
          pendingClear = true;
          return;
        }

        inkLayer.clear();
        filaments = [];
        strokes = [];
        blobs = [];
        splatters = [];
        rivulets = [];
        spawnAccumulator = 0;
        splashAccumulator = 0;
      }

      function cacheInkRgb() {
        const ink = p.color(params.colorInk);
        inkRgb = {
          r: p.red(ink),
          g: p.green(ink),
          b: p.blue(ink),
        };
      }

      function paintBackgroundFallback(g: p5.Graphics) {
        const shadow = p.color(params.colorShadow);
        g.noStroke();
        g.background(p.red(shadow), p.green(shadow), p.blue(shadow));
      }

      function cancelBackgroundRender() {
        backgroundRenderToken += 1;
        if (backgroundRenderFrameId !== null) {
          window.cancelAnimationFrame(backgroundRenderFrameId);
          backgroundRenderFrameId = null;
        }
      }

      function scheduleBackgroundRender(g: p5.Graphics) {
        cancelBackgroundRender();
        const renderToken = backgroundRenderToken;
        const cHigh = p.color(params.colorHighlight);
        const cLow = p.color(params.colorShadow);
        const high = {
          r: p.red(cHigh),
          g: p.green(cHigh),
          b: p.blue(cHigh),
        };
        const low = {
          r: p.red(cLow),
          g: p.green(cLow),
          b: p.blue(cLow),
        };
        const pools = createLightPools(g.width, g.height);
        const density = getGraphicsPixelDensity(g);
        const pixelWidth = Math.max(1, Math.floor(g.width * density));
        const pixelHeight = Math.max(1, Math.floor(g.height * density));
        const sampleStep = Math.max(1, BACKGROUND_SAMPLE_STEP);
        let py = 0;

        g.loadPixels();

        function renderBackgroundChunk() {
          if (renderToken !== backgroundRenderToken || !bgLayer) return;

          const frameBudgetMs =
            presentation === "background" ? 6 : Number.POSITIVE_INFINITY;
          const deadline = performance.now() + frameBudgetMs;

          while (py < pixelHeight && performance.now() < deadline) {
            const y = py / density;
            const ny = y / g.height;
            const dy = ny - 0.5;

            for (let px = 0; px < pixelWidth; px += sampleStep) {
              const x = px / density;
              const nx = x / g.width;
              const dx = nx - 0.5;
              const edgeDistance = Math.sqrt(dx * dx * 0.96 + dy * dy * 0.76);
              const innerVignette = Math.pow(
                p.constrain(edgeDistance * 2.78 - 0.14, 0, 1),
                1.12,
              );
              const shoulderVignette =
                Math.pow(p.constrain(edgeDistance * 1.62, 0, 1), 2.25) * 0.34;
              const vignette = innerVignette + shoulderVignette;
              const smoke =
                (p.noise(x * 0.009 + 70, y * 0.009 + 120) - 0.5) * 0.1 +
                (p.noise(x * 0.028 + 500, y * 0.028 + 10) - 0.5) * 0.028;
              const light = p.constrain(
                0.12 +
                  measurePoolLight(x, y, pools) *
                    params.lightPoolStrength *
                    0.88 +
                  smoke -
                  vignette * params.vignetteStrength * 0.86,
                0,
                1,
              );
              const tone = Math.pow(light, 0.82);

              writeBackgroundSample(
                g.pixels,
                pixelWidth,
                pixelHeight,
                px,
                py,
                sampleStep,
                lerpChannel(low.r, high.r, tone),
                lerpChannel(low.g, high.g, tone),
                lerpChannel(low.b, high.b, tone),
              );
            }

            py += sampleStep;
          }

          if (py < pixelHeight) {
            backgroundRenderFrameId = window.requestAnimationFrame(
              renderBackgroundChunk,
            );
            return;
          }

          backgroundRenderFrameId = null;
          g.updatePixels();
          renderBackgroundGrain(g, density, renderToken);
        }

        if (presentation === "background") {
          backgroundRenderFrameId = window.requestAnimationFrame(
            renderBackgroundChunk,
          );
          return;
        }

        renderBackgroundChunk();
      }

      function renderBackgroundGrain(
        g: p5.Graphics,
        density: number,
        renderToken: number,
      ) {
        if (renderToken !== backgroundRenderToken) return;

        g.noStroke();
        const grainSize = 1 / density;
        for (let i = 0; i < g.width * g.height * 0.0011; i += 1) {
          g.fill(255, 255, 255, p.random(3, 12));
          g.rect(p.random(g.width), p.random(g.height), grainSize, grainSize);
        }
        for (let i = 0; i < g.width * g.height * 0.0014; i += 1) {
          g.fill(0, 0, 0, p.random(5, 24));
          g.rect(p.random(g.width), p.random(g.height), grainSize, grainSize);
        }
        isBackgroundRendered = true;
      }

      function writeBackgroundSample(
        pixels: number[],
        pixelWidth: number,
        pixelHeight: number,
        x: number,
        y: number,
        size: number,
        r: number,
        g: number,
        b: number,
      ) {
        for (let yy = y; yy < Math.min(y + size, pixelHeight); yy += 1) {
          const row = yy * pixelWidth * 4;
          for (let xx = x; xx < Math.min(x + size, pixelWidth); xx += 1) {
            const index = row + xx * 4;
            pixels[index] = r;
            pixels[index + 1] = g;
            pixels[index + 2] = b;
            pixels[index + 3] = 255;
          }
        }
      }

      function lerpChannel(from: number, to: number, amount: number) {
        return Math.round(from + (to - from) * amount);
      }

      function getRenderPixelDensity() {
        return Math.max(
          1,
          Math.min(MAX_RENDER_PIXEL_DENSITY, window.devicePixelRatio || 1),
        );
      }

      function getGraphicsPixelDensity(g: p5.Graphics) {
        return Math.max(1, g.pixelDensity() || 1);
      }

      function configureCanvasSmoothing(target: p5 | p5.Graphics) {
        const context = target.drawingContext as
          CanvasRenderingContext2D | undefined;
        if (!context) return;

        context.imageSmoothingEnabled = true;
        context.imageSmoothingQuality = "high";
      }

      function createLightPools(width: number, height: number) {
        const poolCount = p.floor(p.random(3, 5));
        const pools: {
          x: number;
          y: number;
          rx: number;
          ry: number;
          intensity: number;
          seed: number;
        }[] = [];

        for (let i = 0; i < poolCount; i += 1) {
          pools.push({
            x: width * p.random(0.24, 0.78),
            y: height * p.random(0.14, 0.88),
            rx: width * p.random(0.3, 0.52),
            ry: height * p.random(0.2, 0.42),
            intensity: p.random(0.28, 0.64),
            seed: p.random(1000),
          });
        }

        return pools;
      }

      function measurePoolLight(
        x: number,
        y: number,
        pools: ReturnType<typeof createLightPools>,
      ) {
        let light = 0;

        for (const pool of pools) {
          const dx = (x - pool.x) / pool.rx;
          const dy = (y - pool.y) / pool.ry;
          const distance = Math.sqrt(dx * dx + dy * dy);
          const ragged = p.noise(pool.seed + x * 0.006, pool.seed + y * 0.006);
          const edge = 1 - distance * (0.82 + ragged * 0.34);
          light += Math.pow(Math.max(0, edge), 1.9) * pool.intensity;
        }

        return p.constrain(light, 0, 1);
      }

      function spawnFilaments(frame: number) {
        const frameRate = Math.max(15, Math.min(120, p.frameRate() || 60));
        spawnAccumulator += params.filamentRate / frameRate;

        while (spawnAccumulator >= 1 && filaments.length < MAX_FILAMENTS) {
          filaments.push(createFilament(frame));
          spawnAccumulator -= 1;
        }

        if (filaments.length >= MAX_FILAMENTS) {
          spawnAccumulator = Math.min(spawnAccumulator, 1);
        }
      }

      function createFilament(frame: number) {
        // Triangular distribution biases starts toward the interior so the
        // centre fills in, while still seeding some strokes near the edges.
        const margin = 36;
        const fx = (p.random() + p.random()) * 0.5;
        const fy = (p.random() + p.random()) * 0.5;
        const x = margin + fx * (p.width - margin * 2);
        const y = margin + fy * (p.height - margin * 2);
        const heading = p.random(p.TWO_PI);

        const fil = new InkFilament(p, params, x, y, heading);
        fil.stroke = makeStroke(frame, p.random(218, 250));
        strokes.push(fil.stroke);
        return fil;
      }

      function makeStroke(frame: number, alpha: number): InkStroke {
        return {
          pts: [],
          maxHw: 0,
          done: false,
          settledAt: -1,
          lifetime: p.floor(p.random(260, 460)),
          alpha,
          forcedFadeAt: -1,
        };
      }

      function updateFilaments(frame: number) {
        for (const filament of filaments) {
          updateFilament(filament, frame);
        }

        filaments = filaments.filter(isFilamentAlive);
        trimMarks(frame);
      }

      function updateFilament(filament: InkFilament, frame: number) {
        if (!filament.alive) return;

        filament.age += 1;

        if (filament.pooling) {
          filament.poolAge += 1;

          if (filament.poolBlob) {
            const t = Math.min(1, filament.poolAge / filament.poolDuration);
            filament.poolBlob.radiusX = filament.poolBlob.maxRadiusX * t;
            filament.poolBlob.radiusY = filament.poolBlob.maxRadiusY * t;
          }

          if (filament.poolAge >= filament.poolDuration) {
            if (
              filament.poolBlob &&
              p.random() < 0.5 &&
              rivulets.length < MAX_RIVULETS
            ) {
              const pool = filament.poolBlob;
              rivulets.push(
                makeRivulet(
                  pool.x + p.random(-pool.radiusX, pool.radiusX) * 0.4,
                  pool.y + pool.radiusY * 0.6,
                  Math.max(0.7, pool.radiusX * 0.18),
                  frame,
                ),
              );
            }
            if (
              filament.depth < MAX_BRANCH_DEPTH &&
              filaments.length < MAX_FILAMENTS - 2 &&
              isInsideCanvas(filament.x, filament.y, 30)
            ) {
              spawnBranches(filament, filament.x, filament.y, frame);
            }
            filament.alive = false;
          }
          return;
        }

        filament.branchCooldown -= 1;

        // Fountain-pen motion: a run holds a near-constant heading, then a
        // sharp corner snaps it at the start of the next maneuver.
        if (filament.maneuverTimer <= 0) {
          beginManeuver(filament);
        }
        filament.maneuverTimer -= 1;

        if (p.random() < 0.012) {
          filament.impulse += p.random(-0.03, 0.03);
        }

        const noiseTurn =
          (p.noise(filament.wanderSeed, filament.age * 0.01) - 0.5) *
          params.wander *
          0.5;
        filament.heading +=
          filament.maneuverTurn + noiseTurn + filament.impulse;
        filament.impulse *= 0.85;

        filament.currentSpeedMul +=
          (filament.maneuverSpeedMul - filament.currentSpeedMul) * 0.16;
        const speedNoise = p.noise(filament.speedSeed, filament.age * 0.03);
        const speed =
          filament.speed *
          filament.currentSpeedMul *
          (0.86 + speedNoise * 0.28);
        const nextX = filament.x + Math.cos(filament.heading) * speed;
        const nextY = filament.y + Math.sin(filament.heading) * speed;

        const stepDist = Math.hypot(nextX - filament.x, nextY - filament.y);
        filament.traveled += stepDist;

        // Width is driven by the nib: thick when the stroke crosses the nib
        // broadside, a hairline when it runs along the nib edge, and thinner
        // the faster the pen travels. Taper follows distance along the path.
        const progress = p.constrain(
          filament.traveled / filament.lengthBudget,
          0,
          1,
        );
        const taper = 0.26 + Math.pow(Math.sin(Math.PI * progress), 0.5) * 0.84;
        const nibAlign = Math.abs(
          Math.sin(filament.heading - filament.nibAngle),
        );
        const nibWidth =
          filament.thinRatio +
          (1 - filament.thinRatio) * Math.pow(nibAlign, 1.5);
        const speedFactor = p.constrain(
          1.25 - filament.currentSpeedMul * 0.52,
          0.42,
          1.12,
        );
        const highGrain = p.noise(
          filament.widthSeed + 641,
          filament.age * 0.16,
        );
        const grain = 0.9 + (highGrain - 0.5) * 0.2;
        const hw = Math.max(
          0.12,
          filament.baseWidth * taper * nibWidth * speedFactor * grain,
        );

        filament.strokeStepAcc += stepDist;
        if (filament.stroke && filament.strokeStepAcc >= MIN_STROKE_STEP) {
          filament.strokeStepAcc = 0;
          if (filament.stroke.pts.length >= MAX_STROKE_POINTS) {
            filament.stroke.pts.shift();
          }
          filament.stroke.pts.push(makeStrokePoint(nextX, nextY, hw));
          if (hw > filament.stroke.maxHw) filament.stroke.maxHw = hw;
        }

        if (
          p.random() < params.splatterDensity * 0.005 &&
          isInsideCanvas(nextX, nextY, 24)
        ) {
          addSplatterCluster(
            nextX,
            nextY,
            filament.heading + p.random(-0.8, 0.8),
            frame,
            p.floor(p.random(1, 3)),
            Math.max(1, hw * 2),
          );
        }

        filament.lastX = filament.x;
        filament.lastY = filament.y;
        filament.x = nextX;
        filament.y = nextY;

        // A pool forms only late in the stroke, and rarely, so most paths run
        // their full length rather than being cut short.
        if (
          filament.traveled >= filament.poolTriggerDist &&
          p.random() < params.nodeChance * 1.1 &&
          isInsideCanvas(nextX, nextY, 20)
        ) {
          enterPoolingState(filament, nextX, nextY, frame, Math.max(1, hw * 2));
          return;
        }

        if (
          filament.traveled >= filament.lengthBudget ||
          filament.age >= filament.life ||
          !isInsideCanvas(nextX, nextY, 90)
        ) {
          filament.alive = false;
          finalizeStroke(filament, frame);
        }
      }

      function beginManeuver(filament: InkFilament) {
        // Most corners reverse the turn direction so the path zigzags rather
        // than spiralling; the rest keep direction for the occasional run-on.
        if (p.random() < 0.82) {
          filament.maneuverSign = -filament.maneuverSign;
        }
        if (filament.maneuverSign === 0) {
          filament.maneuverSign = 1;
        }

        const quick = p.random() < 0.5;
        if (quick) {
          filament.maneuverDuration = p.floor(p.random(7, 20));
          filament.maneuverSpeedMul = p.random(1.3, 2.0);
        } else {
          filament.maneuverDuration = p.floor(p.random(26, 72));
          filament.maneuverSpeedMul = p.random(0.4, 0.8);
        }
        filament.maneuverTimer = filament.maneuverDuration;

        // Gentle in-run drift (a slight curve, not a wander).
        filament.maneuverTurn =
          filament.maneuverSign * params.wander * p.random(0, 0.7);

        // Sharp corner applied once, at the start of the run. A reversal of
        // direction reads as the abrupt change of a fountain-pen stroke.
        const corner =
          filament.maneuverSign *
          (p.random() < 0.3 ? p.random(1.9, 2.7) : p.random(0.7, 1.6));
        filament.heading += corner;
      }

      function finalizeStroke(filament: InkFilament, frame: number) {
        if (!filament.stroke || filament.stroke.done) return;
        const stroke = filament.stroke;
        stroke.done = true;
        stroke.settledAt = frame;

        if (!filament.willDrip || stroke.pts.length < 4) return;

        spawnRivuletsFromStroke(stroke, frame);
        stroke.lifetime = Math.max(
          stroke.lifetime,
          p.floor(p.random(420, 640)),
        );
      }

      function spawnRivuletsFromStroke(stroke: InkStroke, frame: number) {
        const pts = stroke.pts;
        const count = p.random() < 0.5 ? 1 : 2;

        for (let n = 0; n < count; n += 1) {
          if (rivulets.length >= MAX_RIVULETS) return;

          let best: StrokePoint | null = null;
          let bestScore = Number.NEGATIVE_INFINITY;
          for (let s = 0; s < 6; s += 1) {
            const pt = pts[p.floor(p.random(pts.length))];
            const score = pt.y + pt.hw * 8 + p.random(0, 30);
            if (score > bestScore) {
              bestScore = score;
              best = pt;
            }
          }

          if (best) {
            rivulets.push(makeRivulet(best.x, best.y, best.hw, frame));
          }
        }
      }

      function makeRivulet(
        x: number,
        y: number,
        hw: number,
        frame: number,
      ): InkRivulet {
        const headHw = Math.max(0.5, hw * p.random(0.55, 0.95));
        return {
          x,
          y,
          vx: p.random(-0.18, 0.18),
          vy: p.random(0.18, 0.5),
          gravity: p.random(0.01, 0.026),
          maxFall: p.random(1.7, 3.4),
          headHw,
          threadHw: Math.max(0.32, headHw * p.random(0.32, 0.5)),
          trail: [{ x, y, hw: headHw }],
          alpha: p.random(170, 222),
          bornAt: frame,
          lifetime: p.floor(p.random(360, 620)),
          wobbleSeed: p.random(10000),
          wobbleAmp: p.random(0.12, 0.42),
          inkBudget: p.random(34, 170),
          traveled: 0,
          stepAcc: 0,
          done: false,
          settleAt: -1,
        };
      }

      function updateRivulets(frame: number) {
        for (const rivulet of rivulets) {
          updateRivulet(rivulet, frame);
        }
      }

      function updateRivulet(rivulet: InkRivulet, frame: number) {
        if (rivulet.done) return;

        rivulet.vy = Math.min(rivulet.maxFall, rivulet.vy + rivulet.gravity);
        const steer =
          (p.noise(rivulet.wobbleSeed, frame * 0.05) - 0.5) * rivulet.wobbleAmp;
        rivulet.vx = rivulet.vx * 0.9 + steer * 0.6;
        rivulet.x += rivulet.vx;
        rivulet.y += rivulet.vy;

        const dist = Math.hypot(rivulet.vx, rivulet.vy);
        rivulet.traveled += dist;
        rivulet.stepAcc += dist;

        const remain = p.constrain(
          1 - rivulet.traveled / rivulet.inkBudget,
          0,
          1,
        );
        if (rivulet.stepAcc >= RIVULET_STEP) {
          rivulet.stepAcc = 0;
          const w = Math.max(0.22, rivulet.threadHw * (0.5 + remain * 0.8));
          rivulet.trail.push({ x: rivulet.x, y: rivulet.y, hw: w });
          if (rivulet.trail.length > MAX_RIVULET_POINTS) {
            rivulet.trail.shift();
          }
        }

        if (
          rivulet.traveled >= rivulet.inkBudget ||
          !isInsideCanvas(rivulet.x, rivulet.y, 60) ||
          remain <= 0.02
        ) {
          rivulet.done = true;
          rivulet.settleAt = frame;
        }
      }

      function makeStrokePoint(x: number, y: number, hw: number): StrokePoint {
        return { x, y, hw };
      }

      function enterPoolingState(
        filament: InkFilament,
        x: number,
        y: number,
        frame: number,
        width: number,
      ) {
        const maxRadius =
          params.inkWeight * p.random(2.4, 6.2) + width * p.random(0.6, 1.2);
        const mX = maxRadius * p.random(0.86, 1.14);
        const mY = maxRadius * p.random(0.84, 1.16);
        const blob: InkBlob = {
          x,
          y,
          radiusX: 0,
          radiusY: 0,
          maxRadiusX: mX,
          maxRadiusY: mY,
          angle: filament.heading + p.random(-0.5, 0.5),
          alpha: p.random(212, 248),
          bornAt: frame,
          lifetime: params.lineLifetime * p.random(0.9, 1.5),
          shapeSeed: p.random(10000),
          highlightOffsetX: p.random(-0.22, -0.08),
          highlightOffsetY: p.random(-0.34, -0.14),
          highlightRadius: p.random(0.07, 0.14),
          highlightStrength: 0,
        };
        blobs.push(blob);
        filament.pooling = true;
        filament.poolAge = 0;
        filament.poolDuration = p.floor(p.random(40, 120));
        filament.poolBlob = blob;

        if (filament.stroke && !filament.stroke.done) {
          filament.stroke.done = true;
          filament.stroke.settledAt = frame;
        }
      }

      function addSplatterCluster(
        x: number,
        y: number,
        heading: number,
        frame: number,
        count: number,
        scale: number,
      ) {
        for (let i = 0; i < count; i += 1) {
          const angle = heading + p.random(-1.45, 1.45);
          const distance = p.random(2, 24 + scale * 1.35);
          const drift = p.random(-6, 6);
          const radius = p.random(0.38, Math.max(0.9, scale * 0.26));

          splatters.push({
            x:
              x +
              Math.cos(angle) * distance +
              Math.cos(heading + p.HALF_PI) * drift,
            y:
              y +
              Math.sin(angle) * distance +
              Math.sin(heading + p.HALF_PI) * drift,
            radiusX: radius * p.random(0.72, 1.28),
            radiusY: radius * p.random(0.64, 1.34),
            angle: angle + p.random(-0.8, 0.8),
            alpha: p.random(105, 188),
            bornAt: frame,
            lifetime: params.lineLifetime * p.random(0.42, 0.82),
            shapeSeed: p.random(10000),
            tailLength: p.random(0.02, 0.18),
            waist: p.random(0.76, 0.94),
          });
        }
      }

      function spawnSplashes(frame: number) {
        const frameRate = Math.max(15, Math.min(120, p.frameRate() || 60));
        splashAccumulator += (params.splatterDensity * 3.2) / frameRate;

        while (splashAccumulator >= 1) {
          splashAccumulator -= 1;
          addSplashAt(
            p.random(p.width * 0.08, p.width * 0.92),
            p.random(p.height * 0.08, p.height * 0.92),
            frame,
          );
        }

        if (splashAccumulator > 2) splashAccumulator = 2;
      }

      function addSplashAt(x: number, y: number, frame: number) {
        const dropCount = p.floor(p.random(4, 10));
        const spread = p.random(6, 22) * (0.7 + params.inkWeight * 0.2);

        if (p.random() < 0.7) {
          splatters.push(
            makeSplatterAt(
              x + p.random(-2, 2),
              y + p.random(-2, 2),
              p.random(0.7, 1.5),
              p.random(140, 200),
              frame,
            ),
          );
        }

        for (let i = 0; i < dropCount; i += 1) {
          const angle = p.random(p.TWO_PI);
          const distance = Math.pow(p.random(), 0.6) * spread;
          splatters.push(
            makeSplatterAt(
              x + Math.cos(angle) * distance,
              y + Math.sin(angle) * distance,
              p.random(0.3, 1.0),
              p.random(90, 170),
              frame,
            ),
          );
        }

        const satellites = p.floor(p.random(0, 4));
        for (let i = 0; i < satellites; i += 1) {
          const angle = p.random(p.TWO_PI);
          const distance = spread * p.random(1.2, 2.2);
          splatters.push(
            makeSplatterAt(
              x + Math.cos(angle) * distance,
              y + Math.sin(angle) * distance,
              p.random(0.22, 0.5),
              p.random(70, 130),
              frame,
            ),
          );
        }

        if (splatters.length > MAX_SPLATTERS) {
          splatters.splice(0, splatters.length - MAX_SPLATTERS);
        }
      }

      function makeSplatterAt(
        x: number,
        y: number,
        radius: number,
        alpha: number,
        frame: number,
      ): InkSplatter {
        return {
          x,
          y,
          radiusX: radius * p.random(0.74, 1.26),
          radiusY: radius * p.random(0.7, 1.3),
          angle: p.random(p.TWO_PI),
          alpha,
          bornAt: frame,
          lifetime: params.lineLifetime * p.random(0.4, 0.85),
          shapeSeed: p.random(10000),
          tailLength: p.random(0.02, 0.16),
          waist: p.random(0.78, 0.95),
        };
      }

      function spawnBranches(
        filament: InkFilament,
        x: number,
        y: number,
        frame: number,
      ) {
        const spread = p.random(0.34, 0.92);
        const skew = p.random(-0.25, 0.25);
        const childA = new InkFilament(
          p,
          params,
          x,
          y,
          filament.heading - spread + skew,
          filament.depth + 1,
        );
        const childB = new InkFilament(
          p,
          params,
          x,
          y,
          filament.heading + spread + skew,
          filament.depth + 1,
        );

        childA.baseWidth *= 0.68;
        childB.baseWidth *= 0.62;
        childA.lengthBudget *= 0.6;
        childB.lengthBudget *= 0.55;
        childA.poolTriggerDist = childA.lengthBudget * p.random(0.6, 0.96);
        childB.poolTriggerDist = childB.lengthBudget * p.random(0.6, 0.96);

        childA.stroke = makeStroke(frame, p.random(200, 240));
        childB.stroke = makeStroke(frame, p.random(200, 240));
        strokes.push(childA.stroke, childB.stroke);

        filaments.push(childA, childB);
        filament.branchCooldown =
          BRANCH_COOLDOWN_FRAMES + p.floor(p.random(24, 90));
      }

      function drawInkMarks(g: p5.Graphics, frame: number) {
        g.noStroke();

        for (const stroke of strokes) {
          if (stroke.pts.length < 2) continue;
          const alpha = calcStrokeAlpha(stroke, frame);
          if (alpha <= 1) continue;
          drawStroke(g, stroke, alpha);
        }

        for (const blob of blobs) {
          const alpha = blob.alpha * ageOpacity(frame, blob);
          if (alpha <= 1 || blob.radiusX < 1) continue;
          drawInkBlob(g, blob, alpha);
        }

        for (const splatter of splatters) {
          const alpha = splatter.alpha * ageOpacity(frame, splatter);
          if (alpha <= 1) continue;
          drawInkSplatter(g, splatter, alpha);
        }

        for (const rivulet of rivulets) {
          let alpha = rivulet.alpha * ageOpacity(frame, rivulet);
          if (rivulet.done) {
            const settleAge = frame - rivulet.settleAt;
            alpha *= p.constrain(1 - settleAge / 240, 0, 1);
          }
          if (alpha <= 1) continue;
          drawRivulet(g, rivulet, alpha);
        }
      }

      function calcStrokeAlpha(stroke: InkStroke, frame: number): number {
        let alpha = stroke.alpha;

        if (stroke.done) {
          const age = Math.max(0, frame - stroke.settledAt);
          const t = p.constrain(age / stroke.lifetime, 0, 1);
          const fadeStart = 0.5;
          if (t >= fadeStart) {
            alpha *= Math.pow(1 - (t - fadeStart) / (1 - fadeStart), 1.8);
          }
        }

        // Capacity overflow drives a stroke into a quick fade rather than
        // deleting it outright, so it always leaves the canvas gracefully.
        if (stroke.forcedFadeAt >= 0) {
          const f = p.constrain(
            (frame - stroke.forcedFadeAt) / FORCED_FADE_FRAMES,
            0,
            1,
          );
          alpha *= Math.pow(1 - f, 1.6);
        }

        return alpha;
      }

      function strokeNormal(
        pts: { x: number; y: number }[],
        i: number,
      ): [number, number] {
        let dx: number, dy: number;
        if (pts.length < 2) return [0, 1];
        if (i === 0) {
          dx = pts[1].x - pts[0].x;
          dy = pts[1].y - pts[0].y;
        } else if (i === pts.length - 1) {
          dx = pts[i].x - pts[i - 1].x;
          dy = pts[i].y - pts[i - 1].y;
        } else {
          dx = pts[i + 1].x - pts[i - 1].x;
          dy = pts[i + 1].y - pts[i - 1].y;
        }
        const len = Math.sqrt(dx * dx + dy * dy);
        if (len < 1e-6) return [0, 1];
        return [-dy / len, dx / len];
      }

      function drawStroke(g: p5.Graphics, stroke: InkStroke, alpha: number) {
        const pts = stroke.pts;
        if (pts.length < 2) return;

        g.fill(inkRgb.r, inkRgb.g, inkRgb.b, alpha);
        g.noStroke();
        g.beginShape();

        for (let i = 0; i < pts.length; i++) {
          const [nx, ny] = strokeNormal(pts, i);
          g.vertex(pts[i].x + nx * pts[i].hw, pts[i].y + ny * pts[i].hw);
        }

        for (let i = pts.length - 1; i >= 0; i--) {
          const [nx, ny] = strokeNormal(pts, i);
          g.vertex(pts[i].x - nx * pts[i].hw, pts[i].y - ny * pts[i].hw);
        }

        g.endShape(p.CLOSE);
      }

      function drawRivulet(g: p5.Graphics, rivulet: InkRivulet, alpha: number) {
        const trail = rivulet.trail;

        if (trail.length >= 2) {
          g.fill(inkRgb.r, inkRgb.g, inkRgb.b, alpha);
          g.noStroke();
          g.beginShape();
          for (let i = 0; i < trail.length; i += 1) {
            const [nx, ny] = strokeNormal(trail, i);
            g.vertex(
              trail[i].x + nx * trail[i].hw,
              trail[i].y + ny * trail[i].hw,
            );
          }
          for (let i = trail.length - 1; i >= 0; i -= 1) {
            const [nx, ny] = strokeNormal(trail, i);
            g.vertex(
              trail[i].x - nx * trail[i].hw,
              trail[i].y - ny * trail[i].hw,
            );
          }
          g.endShape(p.CLOSE);
        }

        const remain = p.constrain(
          1 - rivulet.traveled / rivulet.inkBudget,
          0,
          1,
        );
        const headRadius = rivulet.headHw * (0.5 + remain * 0.9);
        if (headRadius <= 0.4) return;

        g.push();
        g.translate(rivulet.x, rivulet.y);
        g.rotate(Math.atan2(rivulet.vy, rivulet.vx) - p.HALF_PI);
        drawDropletGradient(
          g,
          { shapeSeed: rivulet.wobbleSeed, tailLength: 0.5, waist: 0.86 },
          headRadius * 0.9,
          headRadius * 1.25,
          alpha,
          12,
        );
        g.pop();
      }

      function drawInkBlob(g: p5.Graphics, blob: InkBlob, alpha: number) {
        g.push();
        g.translate(blob.x, blob.y);
        g.rotate(blob.angle);

        drawInkPoolGradient(g, blob, alpha, 34);

        if (blob.highlightStrength > 0) {
          drawInkHighlight(g, blob, alpha);
        }

        g.pop();
      }

      function drawInkSplatter(
        g: p5.Graphics,
        splatter: InkSplatter,
        alpha: number,
      ) {
        g.push();
        g.translate(splatter.x, splatter.y);
        g.rotate(splatter.angle);
        drawDropletGradient(
          g,
          splatter,
          splatter.radiusX,
          splatter.radiusY,
          alpha * 0.72,
          12,
        );
        g.pop();
      }

      function drawInkPoolGradient(
        g: p5.Graphics,
        blob: InkBlob,
        alpha: number,
        pointCount: number,
      ) {
        const rings = [
          { scale: 1.44, opacity: 0.1, roughness: 0.13, seedOffset: 0.7 },
          { scale: 1.22, opacity: 0.2, roughness: 0.11, seedOffset: 9.4 },
          { scale: 1.02, opacity: 0.38, roughness: 0.09, seedOffset: 17.8 },
          { scale: 0.82, opacity: 0.64, roughness: 0.07, seedOffset: 26.1 },
          { scale: 0.62, opacity: 1, roughness: 0.05, seedOffset: 34.5 },
        ];

        for (const ring of rings) {
          g.fill(inkRgb.r, inkRgb.g, inkRgb.b, alpha * ring.opacity);
          drawInkPoolShape(
            g,
            blob,
            ring.scale,
            ring.roughness,
            ring.seedOffset,
            pointCount,
          );
        }
      }

      function drawInkPoolShape(
        g: p5.Graphics,
        blob: InkBlob,
        scale: number,
        roughness: number,
        seedOffset: number,
        pointCount: number,
      ) {
        g.beginShape();
        for (let i = 0; i < pointCount; i += 1) {
          const theta = (i / pointCount) * p.TWO_PI;
          const point = measureInkPoolPoint(
            theta,
            blob,
            scale,
            roughness,
            seedOffset,
          );
          g.vertex(point.x, point.y);
        }
        g.endShape(p.CLOSE);
      }

      function measureInkPoolPoint(
        theta: number,
        blob: InkBlob,
        scale: number,
        roughness: number,
        seedOffset: number,
      ) {
        const xNoise = Math.cos(theta);
        const yNoise = Math.sin(theta);
        const lowNoise =
          p.noise(
            blob.shapeSeed + seedOffset + xNoise * 1.45,
            blob.shapeSeed * 0.31 + yNoise * 1.45,
          ) - 0.5;
        const fineNoise =
          p.noise(
            blob.shapeSeed * 0.73 + seedOffset + xNoise * 3.1,
            blob.shapeSeed * 0.17 + yNoise * 3.1,
          ) - 0.5;
        const wobble =
          Math.sin(theta * 3 + blob.shapeSeed * 0.021 + seedOffset) * 0.018 +
          Math.sin(theta * 5 - blob.shapeSeed * 0.013) * 0.012;
        const radial = p.constrain(
          1 + lowNoise * roughness + fineNoise * roughness * 0.46 + wobble,
          0.82,
          1.2,
        );

        return {
          x: Math.cos(theta) * blob.radiusX * scale * radial,
          y: Math.sin(theta) * blob.radiusY * scale * radial,
        };
      }

      function drawDropletGradient(
        g: p5.Graphics,
        drop: { shapeSeed: number; tailLength: number; waist: number },
        radiusX: number,
        radiusY: number,
        alpha: number,
        pointCount: number,
      ) {
        const rings = [
          { scale: 1.5, opacity: 0.12 },
          { scale: 1.24, opacity: 0.2 },
          { scale: 1.02, opacity: 0.36 },
          { scale: 0.82, opacity: 0.62 },
          { scale: 0.62, opacity: 1 },
        ];

        for (const ring of rings) {
          g.fill(inkRgb.r, inkRgb.g, inkRgb.b, alpha * ring.opacity);
          drawDropletShape(g, drop, radiusX, radiusY, ring.scale, pointCount);
        }
      }

      function drawInkHighlight(g: p5.Graphics, blob: InkBlob, alpha: number) {
        const radius =
          Math.min(blob.radiusX, blob.radiusY) * blob.highlightRadius;
        const x = blob.radiusX * blob.highlightOffsetX;
        const y = blob.radiusY * blob.highlightOffsetY;

        g.push();
        g.translate(x, y);
        g.rotate(-blob.angle * 0.18);
        g.fill(255, 248, 220, alpha * blob.highlightStrength * 0.12);
        g.ellipse(0, 0, radius * 2.6, radius * 1.26);
        g.fill(255, 252, 232, alpha * blob.highlightStrength * 0.24);
        g.ellipse(0, 0, radius * 1.36, radius * 0.58);
        g.pop();
      }

      function drawDropletShape(
        g: p5.Graphics,
        drop: { shapeSeed: number; tailLength: number; waist: number },
        radiusX: number,
        radiusY: number,
        scale: number,
        pointCount: number,
      ) {
        g.beginShape();
        for (let i = 0; i < pointCount; i += 1) {
          const theta = (i / pointCount) * p.TWO_PI;
          const point = measureDropletPoint(
            theta,
            drop,
            radiusX,
            radiusY,
            scale,
          );
          g.vertex(point.x, point.y);
        }
        g.endShape(p.CLOSE);
      }

      function measureDropletPoint(
        theta: number,
        drop: { shapeSeed: number; tailLength: number; waist: number },
        radiusX: number,
        radiusY: number,
        scale: number,
      ) {
        const vertical = -Math.cos(theta);
        const lowerHalf = p.constrain((vertical + 1) / 2, 0, 1);
        const side = Math.sin(theta);
        const waist =
          drop.waist +
          lowerHalf * 0.34 -
          Math.pow(Math.max(0, -vertical), 1.6) * drop.tailLength;
        const drift =
          (p.noise(
            drop.shapeSeed + Math.cos(theta) * 1.4,
            drop.shapeSeed * 0.37 + Math.sin(theta) * 1.4,
          ) -
            0.5) *
          0.035;
        const x =
          side * radiusX * scale * p.constrain(waist + drift, 0.42, 1.18);
        const tail =
          Math.max(0, -vertical) *
          Math.max(0, 1 - Math.abs(side) * 1.25) *
          radiusY *
          drop.tailLength;
        const y = vertical * radiusY * scale - tail * scale;

        return { x, y };
      }

      function cullExpiredMarks(frame: number) {
        strokes = strokes.filter(function keepStroke(stroke) {
          if (
            stroke.forcedFadeAt >= 0 &&
            frame - stroke.forcedFadeAt > FORCED_FADE_FRAMES
          ) {
            return false;
          }
          if (!stroke.done) return true;
          return frame - stroke.settledAt <= stroke.lifetime;
        });
        blobs = blobs.filter(function keepBlob(blob) {
          return frame - blob.bornAt <= blob.lifetime;
        });
        splatters = splatters.filter(function keepSplatter(splatter) {
          return frame - splatter.bornAt <= splatter.lifetime;
        });
        rivulets = rivulets.filter(function keepRivulet(rivulet) {
          if (rivulet.done) return frame - rivulet.settleAt <= 260;
          return frame - rivulet.bornAt <= rivulet.lifetime;
        });
      }

      function trimMarks(frame: number) {
        if (strokes.length > MAX_STROKES) {
          // Don't delete visible strokes; push the oldest completed ones into
          // a quick fade so they exit gracefully instead of popping out.
          let overflow = strokes.length - MAX_STROKES;
          for (const stroke of strokes) {
            if (overflow <= 0) break;
            if (stroke.done && stroke.forcedFadeAt < 0) {
              stroke.forcedFadeAt = frame;
              overflow -= 1;
            }
          }
        }
        if (blobs.length > MAX_BLOBS) {
          blobs.splice(0, blobs.length - MAX_BLOBS);
        }
        if (splatters.length > MAX_SPLATTERS) {
          splatters.splice(0, splatters.length - MAX_SPLATTERS);
        }
        if (rivulets.length > MAX_RIVULETS) {
          rivulets.splice(0, rivulets.length - MAX_RIVULETS);
        }
      }

      function buildStaticComposition() {
        const simulationFrames = 260;
        const targetFilaments = Math.max(
          8,
          Math.floor(params.filamentRate * 16),
        );

        for (let i = 0; i < targetFilaments; i += 1) {
          filaments.push(createFilament(0));
        }

        for (let frame = 1; frame <= simulationFrames; frame += 1) {
          if (frame % 18 === 0 && filaments.length < MAX_FILAMENTS) {
            filaments.push(createFilament(frame));
          }
          if (frame % 52 === 0) {
            addSplashAt(
              p.random(p.width * 0.08, p.width * 0.92),
              p.random(p.height * 0.08, p.height * 0.92),
              frame,
            );
          }
          updateFilaments(frame);
          updateRivulets(frame);
        }

        staticFrame = simulationFrames;
        filaments = [];
        cullExpiredMarks(staticFrame);
      }

      function ageOpacity(
        frame: number,
        mark: { bornAt: number; lifetime: number },
      ) {
        const age = Math.max(0, frame - mark.bornAt);
        const t = p.constrain(age / mark.lifetime, 0, 1);
        if (t < 0.62) return 1;

        return Math.pow(1 - (t - 0.62) / 0.38, 1.8);
      }

      function isFilamentAlive(filament: InkFilament) {
        return filament.alive;
      }

      function isInsideCanvas(x: number, y: number, margin: number) {
        return (
          x >= -margin &&
          x <= p.width + margin &&
          y >= -margin &&
          y <= p.height + margin
        );
      }

      function shouldRebuildStatic(
        nextParams: KineticSumiParams,
        currentParams: KineticSumiParams,
      ) {
        return (
          nextParams.filamentRate !== currentParams.filamentRate ||
          nextParams.travelSpeed !== currentParams.travelSpeed ||
          nextParams.wander !== currentParams.wander ||
          nextParams.lineLifetime !== currentParams.lineLifetime ||
          nextParams.branchChance !== currentParams.branchChance ||
          nextParams.nodeChance !== currentParams.nodeChance ||
          nextParams.splatterDensity !== currentParams.splatterDensity ||
          nextParams.inkWeight !== currentParams.inkWeight ||
          nextParams.colorInk !== currentParams.colorInk
        );
      }

      function getCanvasSize() {
        if (presentation === "background") {
          return {
            width: Math.max(1, container.clientWidth || window.innerWidth),
            height: Math.max(1, container.clientHeight || window.innerHeight),
          };
        }

        return {
          width: PANEL_CANVAS_WIDTH,
          height: PANEL_CANVAS_HEIGHT,
        };
      }
    };
  }
</script>

<div
  class={[
    "kinetic-sumi-frame",
    presentation === "background" && "kinetic-sumi-frame-background",
    isSceneReady && "kinetic-sumi-ready",
  ]}
>
  <div bind:this={container} class="kinetic-sumi-canvas"></div>
</div>

<style>
  .kinetic-sumi-frame {
    position: relative;
    width: min(100%, 720px);
    aspect-ratio: 3 / 4;
    overflow: hidden;
    border-radius: 1.25rem;
    isolation: isolate;
    background: #100f0c;
    box-shadow:
      0 24px 70px rgba(0, 0, 0, 0.36),
      inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  }

  .kinetic-sumi-frame::before,
  .kinetic-sumi-frame::after {
    position: absolute;
    inset: 0;
    pointer-events: none;
    content: "";
  }

  .kinetic-sumi-frame::before {
    z-index: 2;
    background:
      radial-gradient(
        ellipse 58% 46% at 50% 45%,
        rgba(255, 246, 218, 0.3),
        rgba(216, 195, 142, 0.1) 34%,
        transparent 68%
      ),
      radial-gradient(
        ellipse 34% 28% at 62% 58%,
        rgba(255, 255, 255, 0.16),
        transparent 70%
      );
    filter: blur(18px);
    opacity: 0;
    transform: scale(0.9);
  }

  .kinetic-sumi-frame::after {
    z-index: 3;
    background:
      radial-gradient(
        ellipse 78% 68% at 50% 46%,
        transparent 50%,
        rgba(0, 0, 0, 0.18) 74%,
        rgba(0, 0, 0, 0.56) 100%
      ),
      radial-gradient(
        ellipse 105% 84% at 50% 50%,
        transparent 62%,
        rgba(31, 26, 18, 0.24) 100%
      );
    opacity: 0;
    transform: scale(1);
    filter: blur(0);
  }

  .kinetic-sumi-ready::before {
    animation: kinetic-sumi-ignite 1250ms cubic-bezier(0.18, 0.78, 0.22, 1) both;
  }

  .kinetic-sumi-ready::after {
    opacity: 1;
    animation: kinetic-sumi-vignette-pulse 9s ease-in-out 1.2s infinite;
  }

  .kinetic-sumi-frame-background {
    position: fixed;
    inset: 0;
    z-index: 0;
    width: 100vw;
    height: 100dvh;
    aspect-ratio: auto;
    border-radius: 0;
    box-shadow: none;
    pointer-events: none;
    background: transparent;
  }

  .kinetic-sumi-canvas {
    position: relative;
    z-index: 1;
    width: 100%;
    height: 100%;
    opacity: 0;
    filter: blur(10px) brightness(0.62) saturate(0.88);
    transform: scale(1.018);
    transition:
      opacity 1100ms cubic-bezier(0.16, 1, 0.3, 1),
      filter 1200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 1200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .kinetic-sumi-ready .kinetic-sumi-canvas {
    opacity: 1;
    filter: blur(0) brightness(1) saturate(1);
    transform: scale(1);
  }

  .kinetic-sumi-canvas :global(canvas) {
    display: block;
    width: 100% !important;
    height: 100% !important;
  }

  @keyframes kinetic-sumi-ignite {
    0% {
      opacity: 0;
      transform: scale(0.86);
    }
    34% {
      opacity: 0.92;
      transform: scale(1.03);
    }
    100% {
      opacity: 0;
      transform: scale(1.16);
    }
  }

  @keyframes kinetic-sumi-vignette-pulse {
    0%,
    100% {
      opacity: 0.92;
      transform: scale(1);
      filter: blur(0);
    }
    50% {
      opacity: 1;
      transform: scale(1.018);
      filter: blur(2px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .kinetic-sumi-canvas {
      transition-duration: 120ms;
      filter: none;
      transform: none;
    }

    .kinetic-sumi-ready::before {
      animation: none;
      opacity: 0;
    }

    .kinetic-sumi-ready::after {
      animation: none;
      opacity: 0.94;
      transform: none;
      filter: none;
    }
  }
</style>
