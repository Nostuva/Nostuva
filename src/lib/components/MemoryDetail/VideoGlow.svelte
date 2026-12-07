<script lang="ts">
  import {
    effectPageActive,
    observeEffectActivity,
  } from "$lib/motion/activity";
  import { contrastRing, meanEmission, type Emitter } from "./edgeColors";
  import { chromeGuards } from "./glowGuards";
  import {
    GLIDE_GAP_MS,
    LIGHT_SETTLED,
    LightPace,
    REST_GAP_MS,
  } from "./lightPace";
  import {
    createFallbackRadiance,
    createRadiance,
    type Radiance,
  } from "./radianceRenderer";
  import {
    composeScene,
    LAYER_VALUES,
    ringLayers,
    STATIC_TIME,
    type Guard,
    type RadianceGeometry,
    type SceneShape,
  } from "./radianceModel";
  import { LightGlide } from "./ringGlide";
  import { createVideoFrameReader, FrameTainted } from "./videoFrameReader";
  import type { VideoFrameReader } from "./videoFrameReader";

  const SPILL_CONTRAST = 2.2;
  const SPILL: SceneShape = { reach: 0.7, gain: 1.8, contrast: 1 };
  const READ_GAP_MS = 1000 / 12;
  const GLIDE_RATE = 0.011;
  const DRIFT_RATE = 0.5;
  const DRAW_SLACK_MS = 8;
  const MAX_STEP_MS = 100;
  const ONE_SHOT_WAIT_MS = 200;
  const MAX_READ_FAILURES = 4;
  const FALLBACK_CORNER_RADIUS = 24;

  let { video }: { video: HTMLVideoElement } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let ready = $state(false);

  function placeBehindDetailChrome(node: HTMLElement) {
    video.closest("section")?.prepend(node);
    return { destroy: () => node.remove() };
  }

  $effect(() => {
    const media = video;
    const field = canvas;
    if (!field) return;
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const surface = media.closest("section");
    const probe = document
      .createElement("canvas")
      .getContext("2d", { willReadFrequently: true });
    const radiance: Radiance | null =
      createRadiance(field, repaint) ?? createFallbackRadiance(field);
    if (!radiance) return;
    const reader: VideoFrameReader | null = createVideoFrameReader();
    if (!reader) {
      radiance.dispose();
      return;
    }
    const glide = new LightGlide(LAYER_VALUES);
    const pace = new LightPace(() => radiance.minFrameMs);
    let goal: Emitter | null = null;
    let hasTarget = false;
    let layout: { geometry: RadianceGeometry; guards: Guard[] } | null = null;
    let sceneStale = true;
    let elapsed = 0;
    let previous = 0;
    let nextRead = 0;
    let visible = true;
    let away = false;
    let missedFrames = false;
    let unreadable = false;
    let reading = false;
    let rereadQueued = false;
    let generation = 0;
    let failures = 0;
    let raf = 0;
    let frameCallback = 0;
    let drawTimer = 0;
    let oneShot = 0;
    let oneShotTimer = 0;
    let disposed = false;

    function active() {
      return !away && visible && effectPageActive();
    }

    function playing() {
      return active() && !motion.matches && !media.paused && !media.ended;
    }

    function breathing() {
      return hasTarget && active() && !motion.matches && !playing();
    }

    function change() {
      return glide.change(REST_GAP_MS);
    }

    function moving() {
      return hasTarget && change() > LIGHT_SETTLED;
    }

    function retarget() {
      if (!goal || !layout) return false;
      glide.retarget(ringLayers(layout.geometry, goal), meanEmission(goal));
      return true;
    }

    function paint() {
      if (!hasTarget || !layout || !active()) return;
      if (sceneStale) {
        const { layers, pool } = glide;
        radiance!.setScene(
          composeScene(
            layout.geometry,
            layers,
            [pool[0], pool[1], pool[2]],
            layout.guards,
            SPILL,
          ),
        );
        sceneStale = false;
      }
      const still = motion.matches;
      const seconds = still
        ? STATIC_TIME
        : STATIC_TIME + (elapsed / 1000) * DRIFT_RATE;
      radiance!.draw(seconds, still);
      ready = true;
    }

    function repaint() {
      sceneStale = true;
      paint();
    }

    function snapToTarget() {
      glide.snap();
      repaint();
    }

    function accept(next: Emitter) {
      const first = !hasTarget;
      goal = { ...next, ring: contrastRing(next.ring, SPILL_CONTRAST) };
      if (!retarget()) return;
      hasTarget = true;
      if (first || motion.matches) snapToTarget();
      const live = playing();
      pace.steer(change(), !live, performance.now());
      if (frameCallback && moving()) {
        media.cancelVideoFrameCallback?.(frameCallback);
        frameCallback = 0;
      }
      if (drawTimer && (pace.gliding || (!live && !pace.breathingOnly))) {
        clearTimeout(drawTimer);
        drawTimer = 0;
      }
      schedule();
    }

    async function read() {
      if (unreadable || disposed || !active()) return;
      if (reading) {
        rereadQueued = true;
        return;
      }
      reading = true;
      const ticket = generation;
      try {
        const next = await reader!.read(media);
        if (next && !disposed && ticket === generation) accept(next);
        failures = 0;
      } catch (error) {
        if (error instanceof FrameTainted || ++failures >= MAX_READ_FAILURES)
          unreadable = true;
      } finally {
        reading = false;
        if (rereadQueued && !disposed) {
          rereadQueued = false;
          void read();
        }
      }
    }

    function tick(now: number) {
      raf = 0;
      frameCallback = 0;
      if (disposed) return;
      const live = playing();
      if (!live && !breathing()) {
        previous = 0;
        return;
      }
      if (live && now >= nextRead && !reading) {
        nextRead =
          (now - nextRead > READ_GAP_MS ? now : nextRead) + READ_GAP_MS;
        void read();
      }
      pace.steer(change(), !live, now);
      if (!pace.due(now, DRAW_SLACK_MS)) {
        schedule();
        return;
      }
      const interval = previous ? now - previous : 0;
      const step = Math.min(interval, MAX_STEP_MS);
      previous = now;
      pace.drew(now);
      elapsed += live ? step : interval;
      if (moving()) {
        glide.step(step, GLIDE_RATE);
        sceneStale = true;
      }
      paint();
      schedule();
    }

    function drawSoon() {
      const breathing = pace.breathingOnly && !playing();
      const lead = breathing
        ? 0
        : Math.min(DRAW_SLACK_MS / 2, GLIDE_GAP_MS / 4);
      drawTimer = window.setTimeout(
        () => {
          drawTimer = 0;
          if (breathing) tick(performance.now());
          else raf = requestAnimationFrame(tick);
        },
        Math.max(0, pace.wait(performance.now()) - lead),
      );
    }

    function schedule() {
      if (disposed || raf || frameCallback || drawTimer) return;
      const live = playing() && !(unreadable && !hasTarget);
      if (live && media.requestVideoFrameCallback && !moving())
        frameCallback = media.requestVideoFrameCallback(tick);
      else if (live || breathing()) drawSoon();
      else previous = 0;
    }

    function stopLoop() {
      cancelAnimationFrame(raf);
      raf = 0;
      clearTimeout(drawTimer);
      drawTimer = 0;
      if (frameCallback) media.cancelVideoFrameCallback?.(frameCallback);
      frameCallback = 0;
      previous = 0;
    }

    function cancelOneShot() {
      clearTimeout(oneShotTimer);
      oneShotTimer = 0;
      if (oneShot) media.cancelVideoFrameCallback?.(oneShot);
      oneShot = 0;
    }

    function readOnNextFrame() {
      generation++;
      nextRead = 0;
      if (playing() || !active()) return;
      cancelOneShot();
      const run = () => {
        cancelOneShot();
        void read();
      };
      if (!media.requestVideoFrameCallback) {
        run();
        return;
      }
      oneShot = media.requestVideoFrameCallback(run);
      oneShotTimer = window.setTimeout(run, ONE_SHOT_WAIT_MS);
    }

    function paused() {
      stopLoop();
      generation++;
      void read();
      schedule();
    }

    function resume() {
      stopLoop();
      if (!active()) {
        cancelOneShot();
        generation++;
        rereadQueued = false;
        missedFrames = true;
        return;
      }
      pace.restart();
      if (sceneStale) paint();
      if (missedFrames) {
        missedFrames = false;
        readOnNextFrame();
      }
      schedule();
    }

    function leave() {
      away = true;
      resume();
    }

    function back() {
      away = false;
      resume();
    }

    function motionChanged() {
      if (motion.matches && hasTarget) snapToTarget();
      resume();
    }

    function resize() {
      const bounds = field!.getBoundingClientRect();
      const box = media.getBoundingClientRect();
      if (!bounds.width || !bounds.height || !box.width || !box.height) return;
      const radius = parseFloat(getComputedStyle(media).borderTopLeftRadius);
      layout = {
        geometry: {
          width: bounds.width,
          height: bounds.height,
          rect: {
            x: box.left - bounds.left,
            y: box.top - bounds.top,
            width: box.width,
            height: box.height,
          },
          cornerRadius: Number.isFinite(radius)
            ? radius
            : FALLBACK_CORNER_RADIUS,
        },
        guards: chromeGuards(surface, bounds, probe),
      };
      if (!retarget()) return;
      if (hasTarget) repaint();
      else {
        hasTarget = true;
        snapToTarget();
        schedule();
      }
    }

    const observer = new ResizeObserver(resize);
    observer.observe(media);
    observer.observe(field);
    if (media.parentElement) observer.observe(media.parentElement);
    const intersection = new IntersectionObserver(entries => {
      visible = entries[0].isIntersecting;
      resume();
    });
    intersection.observe(media);
    const stopActivity = observeEffectActivity(resume);
    motion.addEventListener("change", motionChanged);
    surface?.addEventListener("animationend", resize);
    surface?.addEventListener("animationcancel", resize);
    const appEvents = {
      "app:background": leave,
      pagehide: leave,
      "app:resume": back,
      pageshow: back,
    };
    for (const [name, listener] of Object.entries(appEvents))
      window.addEventListener(name, listener);
    const videoEvents = {
      loadeddata: readOnNextFrame,
      seeked: readOnNextFrame,
      pause: paused,
      play: resume,
      ended: resume,
      emptied: stopLoop,
    };
    for (const [name, listener] of Object.entries(videoEvents))
      media.addEventListener(name, listener);
    resize();
    readOnNextFrame();
    schedule();
    return () => {
      disposed = true;
      stopLoop();
      cancelOneShot();
      reader.dispose();
      for (const [name, listener] of Object.entries(videoEvents))
        media.removeEventListener(name, listener);
      for (const [name, listener] of Object.entries(appEvents))
        window.removeEventListener(name, listener);
      surface?.removeEventListener("animationend", resize);
      surface?.removeEventListener("animationcancel", resize);
      observer.disconnect();
      intersection.disconnect();
      stopActivity();
      motion.removeEventListener("change", motionChanged);
      radiance.dispose();
    };
  });
</script>

<canvas
  use:placeBehindDetailChrome
  bind:this={canvas}
  class="glow-canvas"
  class:ready
  aria-hidden="true"
></canvas>

<style>
  .glow-canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    pointer-events: none;
    transition: opacity 800ms ease-out;
  }

  .glow-canvas.ready {
    opacity: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .glow-canvas {
      transition: none;
    }
  }
</style>
