<script lang="ts">
  import { onMount } from "svelte";
  import { LotusPondRenderer } from "./lotusPondRenderer";
  import { normalizeKeepOut, type NormalizedRect } from "./lotusLayout";
  import { onPondRipple, pondScene } from "./pondScene.svelte";

  interface Props {
    glowColor?: string;
  }

  let { glowColor = "#f59e0b" }: Props = $props();

  const MAX_PIXEL_RATIO = 1.5;
  const AMBIENT_FRAME_MS = 33;
  const SAMPLE_WINDOW = 240;
  const REMEASURE_DELAY_MS = 700;
  const MERGE_TICK_MS = 14;

  let host = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let renderer = $state<LotusPondRenderer | null>(null);
  let reducedMotion = $state(false);

  let frameId: number | null = null;
  let remeasureTimer: ReturnType<typeof setTimeout> | null = null;
  let measuredScene = "";
  let lastFrameAt = 0;
  const frameSamples: number[] = [];

  function recordFrameCost(cost: number) {
    frameSamples.push(cost);
    if (frameSamples.length > SAMPLE_WINDOW) frameSamples.shift();
    const sorted = [...frameSamples].sort((a, b) => a - b);
    const mean =
      frameSamples.reduce((sum, value) => sum + value, 0) / frameSamples.length;
    (window as unknown as { __pondFrameMs: unknown }).__pondFrameMs = {
      samples: frameSamples.length,
      mean,
      median: sorted[Math.floor(sorted.length * 0.5)],
      p95: sorted[Math.floor(sorted.length * 0.95)],
      max: sorted[sorted.length - 1],
    };
  }

  function drawFrame(now: number) {
    const started = performance.now();
    renderer?.draw(now);
    if (import.meta.env.DEV) recordFrameCost(performance.now() - started);
  }

  function tick(now: number) {
    frameId = requestAnimationFrame(tick);
    if (!renderer) return;
    if (!renderer.isAnimating(now) && now - lastFrameAt < AMBIENT_FRAME_MS) {
      return;
    }
    lastFrameAt = now;
    drawFrame(now);
  }

  function startLoop() {
    if (frameId !== null || reducedMotion) return;
    frameId = requestAnimationFrame(tick);
  }

  function stopLoop() {
    if (frameId === null) return;
    cancelAnimationFrame(frameId);
    frameId = null;
  }

  function frame() {
    const box = host?.getBoundingClientRect();
    if (box && box.width > 0 && box.height > 0) return box;
    return new DOMRect(0, 0, window.innerWidth, window.innerHeight);
  }

  function boxOf(element: Element): DOMRect {
    const mode = element.getAttribute("data-pond-keepout") ?? "";
    if (mode === "text") {
      const range = document.createRange();
      range.selectNodeContents(element);
      return range.getBoundingClientRect();
    }
    const box = element.getBoundingClientRect();
    if (!mode.startsWith("column:")) return box;
    const half =
      Number.parseFloat(mode.slice("column:".length)) *
      Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
    const centre = (box.left + box.right) / 2;
    return new DOMRect(centre - half, box.top, half * 2, box.height);
  }

  function measureKeepOut(): NormalizedRect[] {
    const area = frame();
    const boxes = [...document.querySelectorAll("[data-pond-keepout]")]
      .map(boxOf)
      .filter(box => box.width > 0 && box.height > 0)
      .map(
        box =>
          new DOMRect(
            box.left - area.left,
            box.top - area.top,
            box.width,
            box.height,
          ),
      );
    return normalizeKeepOut(boxes, area.width, area.height);
  }

  function remeasure() {
    renderer?.setKeepOut(measureKeepOut());
    if (reducedMotion) drawFrame(0);
  }

  function scheduleRemeasure() {
    if (remeasureTimer !== null) clearTimeout(remeasureTimer);
    remeasureTimer = setTimeout(remeasure, REMEASURE_DELAY_MS);
  }

  function resizeCanvas() {
    if (!renderer) return;
    const ratio = Math.min(window.devicePixelRatio || 1, MAX_PIXEL_RATIO);
    const area = frame();
    renderer.resize(area.width, area.height, ratio);
    remeasure();
    scheduleRemeasure();
    syncScene();
    if (reducedMotion) drawFrame(0);
  }

  function syncScene() {
    const merge = renderer?.setScene(
      pondScene.key,
      pondScene.day,
      pondScene.todayCount,
      pondScene.pastDays,
      performance.now(),
    );
    if (merge === "merge") navigator.vibrate?.(MERGE_TICK_MS);
    if (!reducedMotion) lastFrameAt = 0;
    if (`${pondScene.key}|${pondScene.day}` !== measuredScene) {
      measuredScene = `${pondScene.key}|${pondScene.day}`;
      remeasure();
      scheduleRemeasure();
    }
    if (reducedMotion) drawFrame(0);
  }

  function handleVisibility() {
    if (document.hidden) stopLoop();
    else startLoop();
  }

  onMount(() => {
    if (!canvas) return;
    const motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedMotion = motionQuery.matches;
    const motionListener = () => {
      reducedMotion = motionQuery.matches;
      renderer?.setReducedMotion(reducedMotion);
      if (reducedMotion) {
        stopLoop();
        drawFrame(0);
      } else {
        startLoop();
      }
    };
    motionQuery.addEventListener("change", motionListener);

    renderer = new LotusPondRenderer(canvas);
    renderer.setReducedMotion(reducedMotion);
    if (import.meta.env.DEV) {
      (window as unknown as { __pondLotuses: unknown }).__pondLotuses = () =>
        renderer?.layoutSnapshot();
    }
    renderer.setGlow(glowColor);
    resizeCanvas();

    const offRipple = onPondRipple((x, y) => {
      if (reducedMotion || document.hidden) return;
      const area = frame();
      renderer?.addRipple(x - area.left, y - area.top, performance.now());
      lastFrameAt = 0;
    });

    window.addEventListener("resize", resizeCanvas);
    document.addEventListener("visibilitychange", handleVisibility);
    const hostSize = new ResizeObserver(resizeCanvas);
    if (host) hostSize.observe(host);
    startLoop();

    return () => {
      hostSize.disconnect();
      stopLoop();
      if (remeasureTimer !== null) clearTimeout(remeasureTimer);
      offRipple();
      motionQuery.removeEventListener("change", motionListener);
      window.removeEventListener("resize", resizeCanvas);
      document.removeEventListener("visibilitychange", handleVisibility);
      renderer = null;
    };
  });

  $effect(() => {
    if (!renderer) return;
    renderer.setGlow(glowColor);
    if (reducedMotion) drawFrame(0);
  });

  $effect(() => {
    void pondScene.key;
    void pondScene.day;
    void pondScene.todayCount;
    void pondScene.pastDays;
    syncScene();
  });
</script>

<div
  bind:this={host}
  class="pond"
  style="--glow: {glowColor};"
  aria-hidden="true"
  data-testid="lotus-pond"
>
  <div class="pool"></div>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .pond {
    position: fixed;
    inset: var(--scene-inset-top, 0px) 0 var(--scene-inset-bottom, 0px)
      var(--scene-inset-left, 0px);
    z-index: 0;
    pointer-events: none;
    overflow: hidden;
    background:
      linear-gradient(
        180deg,
        rgb(5 8 13) 0%,
        rgb(7 11 18) 46%,
        rgb(6 10 16) 100%
      ),
      #07090d;
  }

  .pool {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(
        ellipse 80% 32% at 50% 38%,
        color-mix(in srgb, var(--glow) 22%, transparent) 0%,
        color-mix(in srgb, var(--glow) 16%, transparent) 18%,
        color-mix(in srgb, var(--glow) 9%, transparent) 38%,
        color-mix(in srgb, var(--glow) 4%, transparent) 58%,
        color-mix(in srgb, var(--glow) 1.2%, transparent) 78%,
        transparent 100%
      ),
      radial-gradient(
        ellipse 120% 40% at 50% 104%,
        rgb(18 40 52 / 0.38) 0%,
        rgb(18 40 52 / 0.12) 50%,
        transparent 100%
      );
    animation: pool-breath 7s ease-in-out infinite;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  @keyframes pool-breath {
    0%,
    100% {
      opacity: 0.86;
    }
    50% {
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pool {
      animation: none;
    }
  }
</style>
