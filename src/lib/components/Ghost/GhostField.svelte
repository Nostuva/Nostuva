<script lang="ts">
  import { untrack } from "svelte";
  import { motion } from "$lib/motion/prefs.svelte";
  import {
    effectPageActive,
    observeEffectActivity,
  } from "$lib/motion/activity";
  import { surgeEnvelope } from "$lib/components/Places/deep/surge.svelte";
  import type { Rect } from "$lib/components/Field/types";
  import type { Point } from "./density";
  import { createStage, type PaintState } from "./stage";
  import { ghostSeed } from "./seed";
  import { GHOST_STYLE } from "./style";
  import type { GhostZone } from "./zones";

  interface Props {
    clear?: string;
    tight?: string;
    light?: number;
    density?: number;
    gain?: number;
    surge?: (now: number) => number;
    region?: boolean;
    held?: boolean;
  }

  interface GhostProbe {
    seek(ms: number, lit?: number): void;
    play(): void;
    claim(target: Rect): Point | null;
    outlines(): number;
    visible(): number;
    frames: number;
    scriptMs: number;
  }

  let {
    clear = "",
    tight = "",
    light = 0,
    density = 1,
    gain = 1,
    surge,
    region = false,
    held = false,
  }: Props = $props();
  let canvas: HTMLCanvasElement | undefined = $state();
  let claimOutline: (target: Rect) => Point | null = () => null;
  let pulseSurge: () => void = () => {};
  let repaintStill: () => void = () => {};

  const MAX_RATIO = 1.5;
  const MAX_STEP_MS = 100;
  const FRAME_INTERVAL_MS = 1000 / 30 - 3;
  const ENTRANCE_MS = 1600;
  const LIGHT_SETTLE_MS = 260;
  const SURGE_LIGHT = 0.65;
  const POLL_MS = 400;
  const LANDING_ZONE_MS = 1600;
  const WIDE_ZONE = { padding: 18, feather: 120, share: 0.14 };
  const TIGHT_ZONE = { padding: 6, feather: 36, share: 0 };
  const MIN_FEATHER = 56;

  export function claim(target: Rect): Point | null {
    return claimOutline(target);
  }

  export function pulse() {
    pulseSurge();
  }

  function measuredZones(
    selector: string,
    origin: DOMRect,
    shape: { padding: number; feather: number; share: number },
  ): GhostZone[] {
    if (!selector) return [];
    const feather = shape.share
      ? Math.min(
          shape.feather,
          Math.max(
            MIN_FEATHER,
            shape.share * Math.min(origin.width, origin.height),
          ),
        )
      : shape.feather;
    const zones: GhostZone[] = [];
    for (const element of document.querySelectorAll(selector)) {
      const rect = element.getBoundingClientRect();
      if (rect.width < 1 || rect.height < 1) continue;
      zones.push({
        x: rect.left - origin.left - shape.padding,
        y: rect.top - origin.top - shape.padding,
        w: rect.width + shape.padding * 2,
        h: rect.height + shape.padding * 2,
        feather,
      });
    }
    return zones;
  }

  function zoneSignature(zones: GhostZone[]): string {
    return zones
      .map(zone => [zone.x, zone.y, zone.w, zone.h].map(Math.round).join(","))
      .join("|");
  }

  function run(
    surface: HTMLCanvasElement,
    wide: string,
    close: string,
    reduced: boolean,
  ) {
    const stage = createStage(surface, GHOST_STYLE, ghostSeed());
    const state: PaintState = {
      light: 0,
      entrance: reduced ? 1 : 0,
      still: reduced,
      density: 1,
      gain: 1,
    };
    let elapsed = 0;
    let lastNow = 0;
    let frameId: number | null = null;
    let frozen = false;
    let signature = "";
    let pollId: ReturnType<typeof setInterval> | undefined;
    let disposed = false;
    let pulsedAt = -1e9;
    const probe: GhostProbe = {
      seek(ms, lit = light) {
        frozen = true;
        stop();
        elapsed = ms;
        state.entrance = 1;
        state.light = lit;
        state.density = density;
        state.gain = gain;
        stage.paint(elapsed, state);
      },
      play() {
        frozen = false;
        lastNow = 0;
        schedule();
      },
      claim: target => stage.claim(target),
      outlines: () => stage.outlineCount(),
      visible: () => stage.visibleCount(),
      frames: 0,
      scriptMs: 0,
    };

    claimOutline = target => {
      const centre = stage.claim(target);
      if (centre && (reduced || frozen)) stage.paint(elapsed, state);
      return centre;
    };
    pulseSurge = () => {
      pulsedAt = performance.now();
    };
    repaintStill = () => {
      if (!reduced && !frozen) return;
      state.density = density;
      state.gain = gain;
      stage.paint(elapsed, state);
    };

    function stop() {
      if (frameId !== null) cancelAnimationFrame(frameId);
      frameId = null;
    }

    function layout() {
      const bounds = surface.getBoundingClientRect();
      const ratio = Math.min(window.devicePixelRatio || 1, MAX_RATIO);
      stage.resize(bounds.width, bounds.height, ratio);
      refreshZones(true);
      state.density = density;
      state.gain = gain;
      stage.paint(elapsed, state);
    }

    function refreshZones(force = false) {
      const origin = surface.getBoundingClientRect();
      const zones = [
        ...measuredZones(wide, origin, WIDE_ZONE),
        ...measuredZones(close, origin, TIGHT_ZONE),
      ];
      const next = zoneSignature(zones);
      if (!force && next === signature) return;
      signature = next;
      stage.setZones(zones);
      repaintStill();
    }

    function targetLight(now: number): number {
      const pulsed = surgeEnvelope(now - pulsedAt);
      const external = surge ? surge(now) : 0;
      return Math.max(light, Math.max(pulsed, external) * SURGE_LIGHT);
    }

    function tick(now: number) {
      frameId = null;
      if (disposed || frozen || !effectPageActive()) return;
      if (held) {
        lastNow = 0;
        schedule();
        return;
      }
      if (lastNow !== 0 && now - lastNow < FRAME_INTERVAL_MS) {
        schedule();
        return;
      }
      const began = import.meta.env.DEV ? performance.now() : 0;
      const step = lastNow === 0 ? 0 : Math.min(MAX_STEP_MS, now - lastNow);
      lastNow = now;
      elapsed += step;
      state.entrance = Math.min(1, state.entrance + step / ENTRANCE_MS);
      const wanted = targetLight(now);
      const settle = 1 - Math.exp(-step / LIGHT_SETTLE_MS);
      state.light += (wanted - state.light) * settle;
      if (Math.abs(wanted - state.light) < 0.002) state.light = wanted;
      state.density = density;
      state.gain = gain;
      if (now - pulsedAt < LANDING_ZONE_MS) refreshZones();
      stage.paint(elapsed, state);
      schedule();
      if (import.meta.env.DEV) {
        probe.frames += 1;
        probe.scriptMs += performance.now() - began;
      }
    }

    function schedule() {
      if (disposed || reduced || frozen || frameId !== null) return;
      if (!effectPageActive()) return;
      frameId = requestAnimationFrame(tick);
    }

    function activityChanged() {
      if (effectPageActive()) {
        lastNow = 0;
        schedule();
      } else {
        stop();
      }
    }

    const resizeObserver = new ResizeObserver(() => layout());
    resizeObserver.observe(surface);
    const stopActivity = observeEffectActivity(activityChanged);
    layout();
    if (!reduced) {
      schedule();
      pollId = setInterval(() => refreshZones(), POLL_MS);
    }
    if (import.meta.env.DEV) {
      (window as unknown as { __ghost?: GhostProbe }).__ghost = probe;
    }

    return () => {
      disposed = true;
      stop();
      if (pollId) clearInterval(pollId);
      resizeObserver.disconnect();
      stopActivity();
      stage.clear();
      claimOutline = () => null;
      pulseSurge = () => {};
      repaintStill = () => {};
      if (import.meta.env.DEV) {
        delete (window as unknown as { __ghost?: GhostProbe }).__ghost;
      }
    };
  }

  $effect(() => {
    const surface = canvas;
    if (!surface) return;
    const wide = clear;
    const close = tight;
    const reduced = motion.reduced || !motion.supported;
    return untrack(() => run(surface, wide, close, reduced));
  });

  $effect(() => {
    void density;
    void gain;
    repaintStill();
  });
</script>

<canvas
  bind:this={canvas}
  class="ghost-field"
  class:region
  data-ghost-field
  aria-hidden="true"
></canvas>

<style>
  .ghost-field {
    position: fixed;
    inset: 0;
    z-index: -1;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  .ghost-field.region {
    position: absolute;
    z-index: 0;
  }
</style>
