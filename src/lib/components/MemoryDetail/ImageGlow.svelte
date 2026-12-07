<script lang="ts">
  import type { MemoryColor } from "$types";
  import {
    effectPageActive,
    effectPageVisible,
    observeEffectActivity,
  } from "$lib/motion/activity";
  import {
    averageLight,
    emitterFromPalette,
    emitterFromPixels,
    type Emitter,
    type PaletteLight,
  } from "./edgeColors";
  import { chromeGuards } from "./glowGuards";
  import {
    createFallbackRadiance,
    createRadiance,
    type Radiance,
  } from "./radianceRenderer";
  import { buildScene, STATIC_TIME } from "./radianceModel";
  import { passingShadow, type PassingShadowField } from "./passingShadow";

  const EDGE_SAMPLE_SIZE = 128;
  const MAX_FRAME_STEP_MS = 64;
  const FALLBACK_CORNER_RADIUS = 24;

  let {
    colors = [],
    image,
    dimmed = false,
  }: {
    colors?: MemoryColor[];
    image: HTMLImageElement;
    dimmed?: boolean;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let ready = $state(false);
  let remeasure: (() => void) | null = null;

  $effect(() => {
    if (!dimmed) remeasure?.();
  });

  function placeBehindDetailChrome(node: HTMLCanvasElement) {
    image.closest("section")?.prepend(node);
    return { destroy: () => node.remove() };
  }

  const palette = $derived.by((): PaletteLight[] => {
    const groups: { rgb: number[]; weight: number; lightness: number }[] = [];
    for (const color of colors) {
      if (!/^#(?:[\da-f]{3}|[\da-f]{6})$/i.test(color.hex)) continue;
      if (!Number.isFinite(color.weight) || color.weight <= 0) continue;
      const hex = color.hex.slice(1);
      const full = hex.length === 3 ? [...hex].map(c => c + c).join("") : hex;
      const rgb = [0, 2, 4].map(offset =>
        parseInt(full.slice(offset, offset + 2), 16),
      );
      const lightness =
        (rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722) / 255;
      const group = groups.find(candidate =>
        candidate.rgb.every(
          (channel, i) =>
            Math.abs(
              channel / Math.max(...candidate.rgb, 1) -
                rgb[i] / Math.max(...rgb, 1),
            ) < 0.12,
        ),
      );
      if (group) {
        const total = group.weight + color.weight;
        group.rgb = group.rgb.map(
          (channel, i) =>
            (channel * group.weight + rgb[i] * color.weight) / total,
        );
        group.lightness =
          (group.lightness * group.weight + lightness * color.weight) / total;
        group.weight = total;
      } else groups.push({ rgb, weight: color.weight, lightness });
    }
    const weighted = groups
      .map(color => ({
        ...color,
        energy: color.weight * (0.06 + color.lightness ** 1.35),
      }))
      .sort((a, b) => b.energy - a.energy)
      .slice(0, 4);
    const total = weighted.reduce((sum, color) => sum + color.energy, 0);
    return weighted.map(color => ({
      rgb: { r: color.rgb[0], g: color.rgb[1], b: color.rgb[2] },
      share: color.energy / total,
    }));
  });

  function sampleEmitter(
    target: HTMLImageElement,
    lights: PaletteLight[],
  ): Emitter {
    const fallback = averageLight(lights);
    try {
      const longest = Math.max(target.naturalWidth, target.naturalHeight);
      if (!longest) return emitterFromPalette(lights, fallback);
      const scale = EDGE_SAMPLE_SIZE / longest;
      const width = Math.max(8, Math.round(target.naturalWidth * scale));
      const height = Math.max(8, Math.round(target.naturalHeight * scale));
      const sample = document.createElement("canvas");
      sample.width = width;
      sample.height = height;
      const ctx = sample.getContext("2d", { willReadFrequently: true });
      if (!ctx) return emitterFromPalette(lights, fallback);
      ctx.drawImage(target, 0, 0, width, height);
      const { data } = ctx.getImageData(0, 0, width, height);
      return emitterFromPixels(data, width, height, fallback);
    } catch {
      return emitterFromPalette(lights, fallback);
    }
  }

  $effect(() => {
    const field = canvas;
    const target = image;
    const lights = palette;
    if (!field || !target) return;
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const surface = target.closest("section");
    const probe = document
      .createElement("canvas")
      .getContext("2d", { willReadFrequently: true });
    let radiance: Radiance | null = null;
    let emitter: Emitter | null = null;
    let area: PassingShadowField | null = null;
    let raf = 0;
    let previous = 0;
    let lastDraw = -Infinity;
    let elapsed = 0;
    let visible = true;
    let sized = false;

    function paint(force = false) {
      if (!radiance || !sized || !area) return;
      if (!force && elapsed - lastDraw < radiance.minFrameMs) return;
      lastDraw = elapsed;
      const seconds = motion.matches ? STATIC_TIME : elapsed / 1000;
      radiance.draw(seconds, motion.matches, passingShadow(seconds, area));
      ready = true;
    }

    function frame(now: number) {
      raf = 0;
      if (!effectPageActive() || !visible) return;
      if (previous) elapsed += Math.min(now - previous, MAX_FRAME_STEP_MS);
      previous = now;
      paint();
      if (!motion.matches && effectPageActive() && visible)
        raf = requestAnimationFrame(frame);
    }

    function resume() {
      cancelAnimationFrame(raf);
      raf = 0;
      previous = 0;
      if (motion.matches) paint(true);
      else if (effectPageActive() && visible)
        raf = requestAnimationFrame(frame);
      else if (effectPageVisible() && visible) paint(true);
    }

    function resize() {
      if (!radiance || !emitter) return;
      const bounds = field!.getBoundingClientRect();
      const media = target.getBoundingClientRect();
      if (!bounds.width || !bounds.height || !media.width || !media.height)
        return;
      const radius = parseFloat(getComputedStyle(target).borderTopLeftRadius);
      const { x0, y0, x1, y1 } = emitter.bounds;
      const rect = {
        x: media.left - bounds.left + x0 * media.width,
        y: media.top - bounds.top + y0 * media.height,
        width: (x1 - x0) * media.width,
        height: (y1 - y0) * media.height,
      };
      const cornerRadius = Math.max(
        Number.isFinite(radius) ? radius : FALLBACK_CORNER_RADIUS,
        emitter.cornerRadius * Math.min(rect.width, rect.height),
      );
      radiance.setScene(
        buildScene(
          { width: bounds.width, height: bounds.height, rect, cornerRadius },
          emitter,
          chromeGuards(surface, bounds, probe),
        ),
      );
      area = {
        width: bounds.width,
        height: bounds.height,
        cx: rect.x + rect.width / 2,
        cy: rect.y + rect.height / 2,
        reach: Math.max(rect.width, rect.height),
      };
      sized = true;
      resume();
    }

    radiance = createRadiance(field, resize) ?? createFallbackRadiance(field);
    if (!radiance) return;
    emitter = sampleEmitter(target, lights);
    remeasure = resize;

    const observer = new ResizeObserver(resize);
    observer.observe(target);
    observer.observe(field);
    if (target.parentElement) observer.observe(target.parentElement);
    const intersection = new IntersectionObserver(entries => {
      visible = entries[0].isIntersecting;
      resume();
    });
    intersection.observe(target);
    const stopActivity = observeEffectActivity(resume);
    motion.addEventListener("change", resume);
    surface?.addEventListener("animationend", resize);
    surface?.addEventListener("animationcancel", resize);
    resize();
    return () => {
      remeasure = null;
      surface?.removeEventListener("animationend", resize);
      surface?.removeEventListener("animationcancel", resize);
      cancelAnimationFrame(raf);
      observer.disconnect();
      intersection.disconnect();
      stopActivity();
      motion.removeEventListener("change", resume);
      radiance?.dispose();
    };
  });
</script>

<canvas
  use:placeBehindDetailChrome
  bind:this={canvas}
  class="glow-canvas"
  class:ready
  class:dimmed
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

  .glow-canvas.ready.dimmed {
    opacity: 0;
    transition-duration: 200ms;
  }

  @media (prefers-reduced-motion: reduce) {
    .glow-canvas {
      transition: none;
    }
  }
</style>
