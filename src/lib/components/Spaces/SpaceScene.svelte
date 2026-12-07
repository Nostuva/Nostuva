<script lang="ts">
  import { untrack } from "svelte";
  import { info } from "@tauri-apps/plugin-log";
  import { type as osType } from "@tauri-apps/plugin-os";
  import { motion } from "$lib/motion/prefs.svelte";
  import {
    effectPageActive,
    observeEffectActivity,
  } from "$lib/motion/activity";
  import { noteScenePrefs } from "$lib/runes/noteScenePrefs.svelte";
  import {
    attachScene,
    sceneSupported,
    type SceneHandle,
    type SceneStats,
  } from "$lib/components/MemoryDetail/backgrounds/scene/host";
  import { sceneRatio } from "$lib/components/MemoryDetail/backgrounds/scene/pixelBudget";
  import {
    SPACE_SCENE_GAIN,
    SPACE_SCENE_PLACE,
    scrollingMode,
  } from "$lib/spaces/scene";

  let { scene, remember = true }: { scene: string; remember?: boolean } =
    $props();

  const RESIZE_SETTLE_MS = 180;
  const SCROLL_SETTLE_MS = 200;

  let layer: HTMLDivElement | undefined = $state();
  let canvas: HTMLCanvasElement | undefined = $state();
  let shown = $state(false);
  let failed = $state(false);
  let stats = $state<SceneStats | null>(null);
  let attached: SceneHandle | null = null;
  const reduced = $derived(motion.reduced || !motion.supported);

  function os() {
    try {
      return osType();
    } catch {
      return "unknown";
    }
  }

  $effect(() => {
    if (!sceneSupported()) {
      failed = true;
      return;
    }
    if (!canvas || !layer) return;
    const host = layer;
    const surface = canvas;
    const pinned = untrack(() => scene);
    const kept = untrack(() => remember);
    const platform = os();
    const mode = scrollingMode();
    let box = host.getBoundingClientRect();
    let resizeTimer: ReturnType<typeof setTimeout> | undefined;
    let scrollTimer: ReturnType<typeof setTimeout> | undefined;
    let scrolling = false;

    function ratio() {
      return sceneRatio(
        box.width,
        box.height,
        window.devicePixelRatio,
        platform,
      );
    }

    function size() {
      surface.style.width = `${box.width}px`;
      surface.style.height = `${box.height}px`;
    }

    size();
    const handle: SceneHandle = attachScene(
      surface,
      {
        width: box.width,
        height: box.height,
        ratio: ratio(),
        reducedMotion: untrack(() => reduced),
        active: effectPageActive(),
        pace: untrack(() => noteScenePrefs.pace),
        // WebKitGTK 2.52 races Skia's GPU resource cache between the worker and main thread and kills the web process.
        unaccelerated: platform === "linux",
      },
      {
        attached(resumed) {
          shown = true;
          void info(
            `Space scene ${kept ? `${pinned} ` : ""}${resumed ? "resumed" : "opened"} at ${Math.round(box.width)}×${Math.round(box.height)}, ${mode} while scrolling`,
          ).catch(() => {});
        },
        stats(next) {
          stats = next;
        },
        failed() {
          failed = true;
        },
      },
      kept ? { key: SPACE_SCENE_PLACE, pinned } : { pinned },
    );

    function relayout() {
      box = host.getBoundingClientRect();
      size();
      handle.resize({ width: box.width, height: box.height, ratio: ratio() });
    }

    function resized() {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(relayout, RESIZE_SETTLE_MS);
    }

    function settle() {
      scrolling = false;
      if (mode === "calm") handle.calm(false);
      if (mode === "pause") handle.active(effectPageActive());
    }

    function scrolled() {
      if (!scrolling) {
        scrolling = true;
        if (mode === "calm") handle.calm(true);
        if (mode === "pause") handle.active(false);
      }
      clearTimeout(scrollTimer);
      scrollTimer = setTimeout(settle, SCROLL_SETTLE_MS);
    }

    function activity() {
      handle.active(effectPageActive() && !(scrolling && mode === "pause"));
    }

    attached = handle;
    const resizeObserver = new ResizeObserver(resized);
    resizeObserver.observe(host);
    const stopActivity = observeEffectActivity(activity);
    if (mode !== "full")
      window.addEventListener("scroll", scrolled, { passive: true });

    return () => {
      attached = null;
      handle.detach();
      resizeObserver.disconnect();
      stopActivity();
      clearTimeout(resizeTimer);
      clearTimeout(scrollTimer);
      window.removeEventListener("scroll", scrolled);
    };
  });

  $effect(() => {
    const pace = noteScenePrefs.pace;
    untrack(() => attached?.pace(pace));
  });
</script>

<div class="scene" bind:this={layer} aria-hidden="true">
  {#key reduced}
    {#if !failed}
      <canvas
        bind:this={canvas}
        class="lines"
        class:shown
        style:filter="brightness({SPACE_SCENE_GAIN})"
        data-scene={stats?.scene}
        data-draw-median={stats?.drawMedian.toFixed(2)}
        data-draw-p95={stats?.drawP95.toFixed(2)}
        data-fps={stats?.fps.toFixed(1)}
      ></canvas>
    {/if}
  {/key}
</div>

<style>
  .scene {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: var(--nk-base);
    pointer-events: none;
  }

  .lines {
    position: absolute;
    top: 0;
    left: 0;
    opacity: 0;
    transition: opacity 600ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .lines.shown {
    opacity: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .lines {
      transition: none;
    }
  }
</style>
