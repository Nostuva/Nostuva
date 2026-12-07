<script lang="ts">
  import type { Editor } from "@tiptap/core";
  import { untrack } from "svelte";
  import { info } from "@tauri-apps/plugin-log";
  import { type as osType } from "@tauri-apps/plugin-os";
  import { motion } from "$lib/motion/prefs.svelte";
  import {
    effectPageActive,
    observeEffectActivity,
  } from "$lib/motion/activity";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { noteScenePrefs } from "$lib/runes/noteScenePrefs.svelte";
  import { grainTexture } from "./inkTextures";
  import {
    attachScene,
    sceneSupported,
    type Rehearsal,
    type SceneCatalogEntry,
    type SceneHandle,
    type SceneSteer,
    type SceneWatch,
    type SceneStats,
  } from "./scene/host";
  import { measureChrome, measureText, type Origin } from "./scene/textRects";
  import { sceneRatio } from "./scene/pixelBudget";
  import SceneControls from "./scene/SceneControls.svelte";

  interface Props {
    editor: Editor | null;
  }

  let { editor }: Props = $props();

  const RESIZE_SETTLE_MS = 180;
  const TYPING_SETTLE_MS = 160;
  const CHROME_POLL_MS = 1000;
  const grainUrl = grainTexture(26);

  let layer: HTMLDivElement | undefined = $state();
  let canvas: HTMLCanvasElement | undefined = $state();
  let shown = $state(false);
  let failed = $state(false);
  let viewportWidth = $state(0);
  let viewportHeight = $state(0);
  let rest = $state({ width: 0, height: 0 });
  let stats = $state<SceneStats | null>(null);
  let edited: (() => void) | null = null;
  let attached: SceneHandle | null = null;
  let steer = $state<((steer: SceneSteer) => void) | null>(null);
  let watch = $state<SceneWatch | null>(null);
  let catalog = $state<SceneCatalogEntry[]>([]);
  const transferred = new WeakSet<HTMLCanvasElement>();
  const reduced = $derived(motion.reduced || !motion.supported);
  const pinnedHeight = $derived(
    keyboardInset.height > 0 && rest.height > 0 && rest.width === viewportWidth
      ? rest.height
      : null,
  );

  function os() {
    try {
      return osType();
    } catch {
      return "unknown";
    }
  }

  function ratio(width: number, height: number) {
    return sceneRatio(width, height, window.devicePixelRatio, os());
  }

  function originOf(element: HTMLElement): Origin {
    const box = element.getBoundingClientRect();
    return {
      left: box.left,
      top: box.top,
      width: box.width,
      height: box.height,
    };
  }

  $effect(() => {
    if (keyboardInset.height === 0 && viewportHeight > 0)
      rest = { width: viewportWidth, height: viewportHeight };
  });

  $effect(() => {
    if (!sceneSupported()) {
      failed = true;
      return;
    }
    if (!canvas || !layer || transferred.has(canvas)) return;
    const host = layer;
    const surface = canvas;
    transferred.add(surface);
    let origin = originOf(host);
    let scroller: HTMLElement | null = null;
    let column: Element | null = null;
    let measuredScroll = 0;
    let scrollFrame: number | null = null;
    let measureFrame: number | null = null;
    let resizeTimer: ReturnType<typeof setTimeout> | undefined;
    let typingTimer: ReturnType<typeof setTimeout> | undefined;

    let sentRatio = ratio(origin.width, origin.height);
    let ratioQuery: MediaQueryList | null = null;

    surface.style.width = `${origin.width}px`;
    surface.style.height = `${origin.height}px`;
    const rehearsals: ((status: unknown) => void)[] = [];
    const scene: SceneHandle = attachScene(
      surface,
      {
        width: origin.width,
        height: origin.height,
        ratio: sentRatio,
        reducedMotion: reduced,
        active: effectPageActive(),
        pace: untrack(() => noteScenePrefs.pace),
        // WebKitGTK 2.52 races Skia's GPU resource cache between the worker and main thread and kills the web process.
        unaccelerated: os() === "linux",
      },
      {
        attached(resumed) {
          shown = true;
          void info(
            `Note scene ${resumed ? "resumed" : "opened"} at ${Math.round(origin.width)}×${Math.round(origin.height)}`,
          ).catch(() => {});
        },
        stats(next) {
          stats = next;
        },
        failed() {
          failed = true;
        },
        rehearsed(status) {
          rehearsals.shift()?.(status);
        },
        watched(status, entries) {
          watch = status;
          if (entries) catalog = entries;
        },
      },
    );

    function findPage() {
      if (!scroller?.isConnected) {
        scroller = document.querySelector<HTMLElement>(".note-scroll");
        scroller?.addEventListener("scroll", scrolled, { passive: true });
      }
      if (!column?.isConnected)
        column = scroller?.querySelector(".note-column") ?? null;
    }

    function measure() {
      measureFrame = null;
      const began = performance.now();
      findPage();
      measuredScroll = scroller?.scrollTop ?? 0;
      const rects = column ? measureText(column, origin) : new Float32Array(0);
      const chrome = measureChrome(host, origin);
      surface.dataset.measureMs = (performance.now() - began).toFixed(2);
      surface.dataset.textRects = String(rects.length / 4);
      scene.text({ rects, chrome, scroll: measuredScroll });
    }

    function scheduleMeasure() {
      if (measureFrame === null) measureFrame = requestAnimationFrame(measure);
    }

    function sendScroll() {
      scrollFrame = null;
      const scroll = scroller?.scrollTop ?? 0;
      if (Math.abs(scroll - measuredScroll) > origin.height) scheduleMeasure();
      else scene.text({ scroll });
    }

    function scrolled() {
      if (scrollFrame === null) scrollFrame = requestAnimationFrame(sendScroll);
    }

    function typed() {
      clearTimeout(typingTimer);
      typingTimer = setTimeout(scheduleMeasure, TYPING_SETTLE_MS);
    }

    function relayout() {
      const next = originOf(host);
      const keyboardOnly =
        keyboardInset.height > 0 && Math.abs(next.width - origin.width) < 1;
      if (keyboardOnly) return scheduleMeasure();
      const nextRatio = ratio(next.width, next.height);
      const sized =
        Math.abs(next.width - origin.width) >= 1 ||
        Math.abs(next.height - origin.height) >= 1 ||
        nextRatio !== sentRatio;
      origin = next;
      if (sized) {
        sentRatio = nextRatio;
        surface.style.width = `${origin.width}px`;
        surface.style.height = `${origin.height}px`;
        scene.resize({
          width: origin.width,
          height: origin.height,
          ratio: sentRatio,
        });
      }
      scheduleMeasure();
    }

    function resized() {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(relayout, RESIZE_SETTLE_MS);
    }

    function watchRatio() {
      ratioQuery?.removeEventListener("change", ratioChanged);
      ratioQuery = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      ratioQuery.addEventListener("change", ratioChanged);
    }

    function ratioChanged() {
      watchRatio();
      resized();
    }

    attached = scene;
    if (import.meta.env.DEV) steer = scene.steer;
    if (import.meta.env.DEV)
      (window as unknown as { __noteScene: unknown }).__noteScene = {
        rehearse: (rehearsal: Rehearsal) =>
          new Promise(resolve => {
            rehearsals.push(resolve);
            scene.rehearse(rehearsal);
          }),
      };

    const resizeObserver = new ResizeObserver(resized);
    resizeObserver.observe(host);
    watchRatio();
    const stopActivity = observeEffectActivity(() =>
      scene.active(effectPageActive()),
    );
    const poll = setInterval(() => {
      if (effectPageActive()) scheduleMeasure();
    }, CHROME_POLL_MS);
    window.addEventListener("input", typed, true);
    edited = typed;
    void document.fonts?.ready.then(scheduleMeasure);
    scheduleMeasure();

    return () => {
      scene.detach();
      resizeObserver.disconnect();
      ratioQuery?.removeEventListener("change", ratioChanged);
      stopActivity();
      clearInterval(poll);
      clearTimeout(resizeTimer);
      clearTimeout(typingTimer);
      if (scrollFrame !== null) cancelAnimationFrame(scrollFrame);
      if (measureFrame !== null) cancelAnimationFrame(measureFrame);
      window.removeEventListener("input", typed, true);
      edited = null;
      attached = null;
      steer = null;
      scroller?.removeEventListener("scroll", scrolled);
    };
  });

  $effect(() => {
    const pace = noteScenePrefs.pace;
    untrack(() => attached?.pace(pace));
  });

  $effect(() => {
    if (!editor || editor.isDestroyed) return;
    const target = editor;
    function changed({
      transaction,
    }: {
      transaction: { docChanged: boolean };
    }) {
      if (transaction.docChanged) edited?.();
    }
    target.on("transaction", changed);
    return () => {
      target.off("transaction", changed);
    };
  });
</script>

<svelte:window
  bind:innerWidth={viewportWidth}
  bind:innerHeight={viewportHeight}
/>

{#if import.meta.env.DEV && steer && !failed}
  <SceneControls status={watch} {catalog} {steer} />
{/if}

<div
  class="scene"
  bind:this={layer}
  aria-hidden="true"
  style:height={pinnedHeight === null ? null : `${pinnedHeight}px`}
  style:bottom={pinnedHeight === null ? null : "auto"}
>
  <div class="paper"></div>
  {#key reduced}
    {#if !failed}
      <canvas
        bind:this={canvas}
        class="lines"
        class:shown
        data-scene={stats?.scene}
        data-scene-changing={stats?.changing}
        data-scene-next-in={stats?.nextIn}
        data-draw-median={stats?.drawMedian.toFixed(2)}
        data-draw-p95={stats?.drawP95.toFixed(2)}
        data-fps={stats?.fps.toFixed(1)}
      ></canvas>
    {/if}
  {/key}
  <div class="grain" style:background-image="url({grainUrl})"></div>
</div>

<style>
  .scene {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    background: var(--nk-base);
    pointer-events: none;
  }

  .paper,
  .grain {
    position: absolute;
    inset: 0;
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

  .grain {
    background-size: 192px 192px;
    opacity: 0.5;
  }

  @media (prefers-reduced-motion: reduce) {
    .lines {
      transition: none;
    }
  }
</style>
