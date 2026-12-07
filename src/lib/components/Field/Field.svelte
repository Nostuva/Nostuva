<script lang="ts">
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { onMount } from "svelte";
  import type { Snippet } from "svelte";
  import { motion } from "$lib/motion/prefs.svelte";
  import type { Memory } from "$types";
  import { buildItems, chooseFieldMemories, repeatItems } from "./choose";
  import { composedPose, layoutHomes } from "./compositions";
  import { STILL_TRAVEL, surgeEnvelope, travelRate } from "./depth";
  import FieldFace from "./FieldFace.svelte";
  import {
    flightAt,
    flightSettled,
    rebaseFlight,
    type FlightStart,
  } from "./flight";
  import { veilText } from "./veil";
  import {
    CARD_W,
    adopt,
    claim,
    easeOut,
    ghostOf,
    lerp,
    lift,
    liftProbe,
    placed,
    preferredIds,
    registerField,
    smooth,
    stagger,
    takeOrphans,
    type Snap,
    type Tile,
  } from "./lift.svelte";
  import {
    FIELD_LIMIT,
    type CompositionName,
    type Ctx,
    type FieldItem,
    type PoseFn,
    type Rect,
  } from "./types";

  interface Props {
    memories: readonly Memory[];
    composition?: CompositionName;
    focus?: readonly string[];
    dim?: number;
    overlay?: Snippet<[FieldItem]>;
    scene?: Snippet<[Rect]>;
    above?: Snippet<[Rect]>;
    frame?: (ms: number) => void;
    pose?: PoseFn;
    prefer?: readonly string[];
    revision?: unknown;
    onitems?: (items: FieldItem[]) => void;
    fill?: number;
    surge?: unknown;
    far?: boolean;
    clear?: () => Rect[];
    veiled?: boolean;
    restFps?: number;
  }

  let {
    memories,
    composition = "drift",
    focus = [],
    dim = 0,
    overlay,
    scene,
    above,
    frame,
    pose: poseOf,
    prefer = [],
    revision,
    onitems,
    fill = 0,
    surge,
    far = false,
    clear,
    veiled = false,
    restFps,
  }: Props = $props();

  interface Live {
    el?: HTMLElement;
    x: number;
    y: number;
    s: number;
    r: number;
    o: number;
    z: number;
    ready: boolean;
    wait: number;
    fx: number;
    fog: number;
    flight?: Flight;
  }

  interface Flight extends FlightStart {
    t0: number;
    ghost: HTMLElement;
    body: HTMLElement | null;
  }

  const OUT_MS = 560;
  const SMOOTH_SECONDS = 0.13;
  const PARALLAX_SECONDS = 0.6;
  const OPACITY_SECONDS = 0.25;
  const SURGE_MS = 1400;
  const SCROLL_TRAVEL = 0.0025;
  const SCROLL_SECONDS = 0.5;
  const CLEAR_SAMPLE_MS = 50;
  const FOG_GRAIN = 20;
  const TILT_PERSPECTIVE = 900;
  const SETTLE_MS = 4000;
  const BUSY_MS = 300;
  const MAX_STEP_SECONDS = 0.05;
  const MAX_REST_STEP_SECONDS = 0.25;
  const SETTLED = 0.002;
  const FOCUS_GATED = ["linux", "macos", "windows"].includes(getOsType());

  const preferred = preferredIds();
  let unreadable = $state<ReadonlySet<string>>(new Set());
  const items = $derived(
    repeatItems(
      buildItems(
        chooseFieldMemories(memories, {
          limit: FIELD_LIMIT,
          prefer: [...prefer, ...preferred],
          skip: unreadable,
        }),
      ),
      fill,
    ),
  );
  const rect = $state<Rect>({ x: 0, y: 0, w: 0, h: 0 });
  const bounds: Rect = { x: 0, y: 0, w: 0, h: 0 };
  const homes = $derived(
    layoutHomes(
      items,
      Math.max(0.5, Math.min(2.2, rect.w / Math.max(1, rect.h))),
    ),
  );
  const unit = $derived(
    Math.min(1.15, Math.max(0.42, Math.min(rect.w, rect.h * 1.25) / 840)),
  );
  const focusSet = $derived(new Set(focus));
  const light = $derived(1 - Math.min(1, Math.max(0, dim)) * 0.75);

  const live = new Map<string, Live>();
  const ready = new Set<string>();
  let hidden = false;
  let offscreen = false;
  let unfocused = false;
  let settleUntil = 0;
  let stoppedAt = 0;
  let raf = 0;
  let restTimer: ReturnType<typeof setTimeout> | undefined;
  let busyUntil = 0;
  let last = 0;
  let started = 0;
  let pointerX = 0;
  let pointerY = 0;
  let parallaxX = 0;
  let parallaxY = 0;
  let travel = 0;
  let surgeAt = -Infinity;
  let scrolled = 0;
  let scrollPending = 0;
  let clearZones: Rect[] = [];
  let clearSampledAt = -Infinity;
  const pointer = { x: 0, y: 0 };
  let box: HTMLElement;

  function trackCard(id: string) {
    return (el: HTMLElement) => {
      let entry = live.get(id);
      if (!entry) {
        entry = {
          x: 0,
          y: 0,
          s: 1,
          r: 0,
          o: 0,
          z: 0,
          ready: false,
          wait: 0,
          fx: -1,
          fog: -1,
        };
        live.set(id, entry);
      }
      entry.el = el;
      return () => {
        if (live.get(id)?.el === el) live.delete(id);
      };
    };
  }

  function heightOf(id: string) {
    return live.get(id)?.el?.offsetHeight ?? 0;
  }

  function origin() {
    const bounds = box.getBoundingClientRect();
    return { x: bounds.left, y: bounds.top };
  }

  let boxLeft = 0;

  function holdOnScreen() {
    const left = origin().x;
    const dx = boxLeft - left;
    boxLeft = left;
    if (!dx) return;
    const now = performance.now();
    for (const e of live.values()) {
      e.x += dx;
      if (e.flight) {
        const elapsed = Math.max(0, now - e.flight.t0);
        rebaseFlight(
          e.flight,
          easeOut(Math.min(1, elapsed / OUT_MS)),
          OUT_MS - elapsed,
          now,
          e,
          dx,
        );
      }
      if (e.el)
        e.el.style.transform = e.el.style.transform.replace(
          /^translate3d\(([^,]*),/,
          `translate3d(${e.x.toFixed(1)}px,`,
        );
    }
  }

  function isReady(item: FieldItem) {
    return item.memory.type !== "image" || ready.has(item.memory.id);
  }

  function markReady(id: string) {
    ready.add(id);
    wake();
  }

  function dropFace(id: string) {
    unreadable = new Set(unreadable).add(id);
  }

  function sampleClear(now: number) {
    if (!clear || now - clearSampledAt < CLEAR_SAMPLE_MS) return;
    clearSampledAt = now;
    const here = origin();
    clearZones = clear().map(zone => ({
      x: zone.x - here.x,
      y: zone.y - here.y,
      w: zone.w,
      h: zone.h,
    }));
  }

  function advanceTravel(dt: number, surgeNow: number) {
    const reading = window.scrollY;
    scrollPending += (reading - scrolled) * SCROLL_TRAVEL;
    scrolled = reading;
    const applied = scrollPending * (1 - Math.exp(-dt / SCROLL_SECONDS));
    scrollPending -= applied;
    travel += dt * travelRate(surgeNow) + applied;
  }

  function step(now: number) {
    raf = 0;
    if (hidden || offscreen || bounds.w === 0) return;
    const began = performance.now();
    const still = motion.reduced;
    const dt = Math.min(
      restFps ? MAX_REST_STEP_SECONDS : MAX_STEP_SECONDS,
      Math.max(0.001, (now - last) / 1000),
    );
    last = now;
    const t = still ? 0 : (now - started) / 1000;
    const drag = 1 - Math.exp(-dt / PARALLAX_SECONDS);
    parallaxX += (pointerX - parallaxX) * drag;
    parallaxY += (pointerY - parallaxY) * drag;
    pointer.x = parallaxX;
    pointer.y = parallaxY;
    const surgeNow = still ? 0 : surgeEnvelope((now - surgeAt) / SURGE_MS);
    if (!still) advanceTravel(dt, surgeNow);
    sampleClear(now);
    const ctx: Ctx = {
      t,
      now,
      rect: bounds,
      unit,
      still,
      travel: still ? STILL_TRAVEL : travel,
      surge: surgeNow,
      far,
      pointer,
      clear: clearZones,
      heightOf,
    };
    const follow = still ? 1 : 1 - Math.exp(-dt / SMOOTH_SECONDS);
    const fade = still ? 1 : 1 - Math.exp(-dt / OPACITY_SECONDS);
    let flying = 0;
    let base: { x: number; y: number } | undefined;

    for (let i = 0; i < items.length; i++) {
      const item = items[i];
      const e = live.get(item.id);
      const home = homes[i];
      if (!e?.el || !home) continue;
      const pose = poseOf
        ? poseOf(item, home, ctx)
        : composedPose(composition, item, home, ctx, focusSet);
      const zc = Math.min(1.3, Math.max(0, pose.z));
      const exact = !!pose.exact;
      const sway = still || exact ? 0 : (pose.sway ?? 1) * (0.35 + zc);
      const parallax = still || exact ? 0 : (zc - 0.35) * 26 * unit;
      const gx =
        pose.u * bounds.w +
        Math.sin(t * 0.21 + item.phase) * 15 * unit * sway +
        parallaxX * parallax;
      const gy =
        pose.v * bounds.h +
        Math.cos(t * 0.17 + item.phase * 1.3) * 11 * unit * sway +
        parallaxY * parallax * 0.7;
      const gs = exact
        ? (pose.s ?? 1)
        : unit * (0.36 + 0.62 * zc) * (pose.s ?? 1);
      const gr =
        (pose.r ?? 0) +
        (still || exact ? 0 : Math.sin(t * 0.13 + item.phase) * 1.4 * sway);
      const depth = exact ? 1 : 0.3 + 0.7 * Math.pow(Math.min(1, zc), 1.1);
      let go = Math.max(0, Math.min(1, pose.o * depth * light));

      if (!e.ready) {
        const tile = still ? undefined : claim(item.id);
        e.ready = true;
        e.z = pose.z;
        if (tile) {
          const claimed = performance.now();
          base ??= origin();
          const ghost = ghostOf(tile);
          const body = e.el.querySelector<HTMLElement>(".body");
          e.el.appendChild(ghost);
          ghost.style.opacity = "1";
          if (body) body.style.opacity = "0";
          e.x = tile.rect.x + tile.rect.w / 2 - base.x;
          e.y = tile.rect.y + tile.rect.h / 2 - base.y;
          e.s = tile.rect.w / CARD_W;
          e.r = 0;
          e.o = 1;
          e.flight = {
            t0: now + stagger(tile.rect, 140),
            ghost,
            body,
            fromX: e.x,
            fromY: e.y,
            fromS: e.s,
            fromR: 0,
            rebasedAt: null,
            settleMs: 0,
          };
          liftProbe.frame?.("claim", performance.now() - claimed);
        } else if (still) {
          e.x = gx;
          e.y = gy;
          e.s = gs;
          e.r = gr;
          e.o = go;
        } else {
          e.x = gx;
          e.y = gy;
          e.s = gs * 0.9;
          e.r = gr;
          e.o = 0;
          if (lift.phase === "out") e.wait = now + 220 + item.rank * 260;
        }
      }
      if (e.wait) {
        if (now < e.wait) go = 0;
        else e.wait = 0;
      }
      if (!e.flight && !isReady(item)) go = 0;

      const flight = e.flight;
      if (flight) {
        const progress = Math.min(1, Math.max(0, (now - flight.t0) / OUT_MS));
        const q = easeOut(progress);
        ({
          x: e.x,
          y: e.y,
          s: e.s,
          r: e.r,
        } = flightAt(flight, q, now, { x: gx, y: gy, s: gs, r: gr }));
        e.o = lerp(1, go, q);
        e.z = pose.z;
        const faceReady = isReady(item) || progress < 1;
        const handoff = faceReady ? smooth((progress - 0.1) / 0.5) : 0;
        flight.ghost.style.opacity = String(1 - handoff);
        if (flight.body) {
          flight.body.style.opacity = String(
            faceReady ? smooth((progress - 0.04) / 0.5) : 0,
          );
        }
        if (
          progress >= 1 &&
          flightSettled(flight, now) &&
          (isReady(item) || now - flight.t0 > OUT_MS + 1200)
        ) {
          flight.ghost.remove();
          if (flight.body) flight.body.style.opacity = "";
          e.flight = undefined;
        }
        flying += 1;
      } else if (exact) {
        e.x = gx;
        e.y = gy;
        e.s = gs;
        e.r = gr;
        e.z = pose.z;
        e.o += (go - e.o) * fade;
      } else {
        const dx = gx - e.x;
        const dy = gy - e.y;
        const ds = gs - e.s;
        const dop = go - e.o;
        e.x += dx * follow;
        e.y += dy * follow;
        e.s += ds * follow;
        e.r += (gr - e.r) * follow;
        e.o += dop * follow;
        e.z += (pose.z - e.z) * follow;
      }

      const el = e.el;
      const tilt = exact
        ? ` perspective(${TILT_PERSPECTIVE}px) rotateY(${(pose.yaw ?? 0).toFixed(1)}deg) rotateX(${(pose.pitch ?? 0).toFixed(1)}deg)`
        : "";
      el.style.transform = `translate3d(${e.x.toFixed(1)}px,${e.y.toFixed(1)}px,0)${tilt} rotate(${e.r.toFixed(2)}deg) scale(${e.s.toFixed(3)})`;
      el.style.opacity = e.o.toFixed(3);
      if (exact) {
        const fog = Math.round((pose.fog ?? 0) * FOG_GRAIN);
        if (e.fog !== fog) {
          e.fog = fog;
          el.style.setProperty("--fog", String(fog / FOG_GRAIN));
        }
      }
      const fx = Math.round((pose.fx ?? 1) * 50) / 50;
      if (e.fx !== fx) {
        e.fx = fx;
        el.style.setProperty("--fx", String(fx));
      }
      const zi = e.flight ? 300 : Math.round(e.z * 100);
      if (el.dataset.zi !== String(zi)) {
        el.dataset.zi = String(zi);
        el.style.zIndex = String(zi);
      }
    }

    if (lift.phase === "out" && flying === 0 && now - started > 400) placed();
    frame?.(performance.now() - began);
    if (still) return;
    if (unfocused && now > settleUntil) stoppedAt = now;
    else if (restFps && atRest(now, surgeNow, flying))
      restTimer = setTimeout(() => {
        restTimer = undefined;
        raf = requestAnimationFrame(step);
      }, 1000 / restFps);
    else raf = requestAnimationFrame(step);
  }

  function atRest(now: number, surgeNow: number, flying: number) {
    return (
      now > busyUntil &&
      surgeNow === 0 &&
      flying === 0 &&
      Math.abs(scrollPending) < SETTLED &&
      Math.abs(pointerX - parallaxX) < SETTLED &&
      Math.abs(pointerY - parallaxY) < SETTLED
    );
  }

  function halt() {
    clearTimeout(restTimer);
    restTimer = undefined;
    cancelAnimationFrame(raf);
    raf = 0;
    stoppedAt = performance.now();
  }

  function wake() {
    if (hidden || offscreen) return;
    const now = performance.now();
    busyUntil = now + BUSY_MS;
    if (unfocused) settleUntil = now + SETTLE_MS;
    if (restTimer) {
      clearTimeout(restTimer);
      restTimer = undefined;
      raf = requestAnimationFrame(step);
      return;
    }
    if (raf) return;
    if (stoppedAt) {
      started += now - stoppedAt;
      stoppedAt = 0;
    }
    last = now;
    raf = requestAnimationFrame(step);
  }

  $effect(() => {
    onitems?.(items);
  });

  $effect(() => {
    void composition;
    void focusSet;
    void light;
    void items;
    void rect.w;
    void rect.h;
    void motion.reduced;
    void homes;
    void revision;
    void poseOf;
    wake();
  });

  let surgeSeen: unknown;
  let surgeArmed = false;

  $effect(() => {
    const token = surge;
    if (!surgeArmed) {
      surgeArmed = true;
      surgeSeen = token;
      return;
    }
    if (token === surgeSeen) return;
    surgeSeen = token;
    surgeAt = performance.now();
    wake();
  });

  onMount(() => {
    started = performance.now();
    scrolled = window.scrollY;
    bounds.w = rect.w = box.clientWidth;
    bounds.h = rect.h = box.clientHeight;
    boxLeft = origin().x;
    adopt(items.map(item => item.id));
    const base = origin();
    for (const tile of takeOrphans()) {
      const ghost = ghostOf(tile);
      ghost.style.cssText += `;left:${tile.rect.x - base.x}px;top:${tile.rect.y - base.y}px;width:${tile.rect.w}px;height:${tile.rect.h}px;transform:none;opacity:1;z-index:1;transition:opacity 320ms ease-out ${Math.round(stagger(tile.rect, 120))}ms`;
      box.appendChild(ghost);
      requestAnimationFrame(() =>
        requestAnimationFrame(() => (ghost.style.opacity = "0")),
      );
      setTimeout(() => ghost.remove(), 700);
    }

    const unregister = registerField(() => {
      const out: Snap[] = [];
      const here = origin();
      for (const item of items) {
        const e = live.get(item.id);
        const face = e?.el?.querySelector<HTMLElement>(".face");
        if (!e || !face || !e.ready || e.o < 0.04) continue;
        const x = e.x + here.x;
        const y = e.y + here.y;
        if (x < -60 || y < -60 || x > innerWidth + 60 || y > innerHeight + 60)
          continue;
        const copy = face.cloneNode(true) as HTMLElement;
        copy.style.transition = "none";
        copy.style.opacity = "1";
        out.push({ id: item.id, x, y, s: e.s, r: e.r, o: e.o, face: copy });
      }
      return out;
    });

    const resize = new ResizeObserver(([entry]) => {
      bounds.w = rect.w = entry.contentRect.width;
      bounds.h = rect.h = entry.contentRect.height;
      holdOnScreen();
      wake();
    });
    resize.observe(box);

    const watch = new IntersectionObserver(([entry]) => {
      offscreen = !entry.isIntersecting;
      if (offscreen) halt();
      else wake();
    });
    watch.observe(box);

    const onVisibility = () => {
      hidden = document.hidden;
      if (hidden) halt();
      else wake();
    };
    const onFocusChange = () => {
      unfocused = FOCUS_GATED && !document.hasFocus();
      wake();
    };
    const onMove = (event: PointerEvent) => {
      if (event.pointerType === "touch") return;
      pointerX = (event.clientX / innerWidth - 0.5) * 2;
      pointerY = (event.clientY / innerHeight - 0.5) * 2;
      if (restFps) wake();
    };
    const onScroll = () => {
      if (restFps) wake();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pointermove", onMove, { passive: true });
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("focus", onFocusChange);
    window.addEventListener("blur", onFocusChange);
    hidden = document.hidden;
    unfocused = FOCUS_GATED && !document.hasFocus();
    wake();

    return () => {
      unregister();
      clearTimeout(restTimer);
      cancelAnimationFrame(raf);
      raf = 0;
      resize.disconnect();
      watch.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("focus", onFocusChange);
      window.removeEventListener("blur", onFocusChange);
    };
  });
</script>

<div class="field" bind:this={box} aria-hidden="true" inert>
  {#if scene}<div class="scene">{@render scene(rect)}</div>{/if}
  {#each items as item (item.id)}
    {@const id = item.id}
    <div
      class="fc"
      data-id={id}
      data-type={item.memory.type}
      {@attach trackCard(id)}
    >
      <div class="body">
        <div class="face" {@attach veiled ? veilText : undefined}>
          <FieldFace
            memory={item.memory}
            onready={markReady}
            onfail={dropFace}
          />
        </div>
        {#if overlay}<div class="overlay">{@render overlay(item)}</div>{/if}
      </div>
    </div>
  {/each}
  {#if above}<div class="above">{@render above(rect)}</div>{/if}
</div>

<style>
  .field {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    contain: strict;
  }

  .scene {
    position: absolute;
    inset: 0;
  }

  .fc {
    position: absolute;
    top: 0;
    left: 0;
    width: 150px;
    translate: -50% -50%;
    opacity: 0;
    will-change: transform, opacity;
  }

  .face:global(.nk-veiled) {
    position: relative;
  }

  .face:global(.nk-veiled) > :global(:not(.nk-veiled-copy)) {
    visibility: hidden;
  }

  .face :global(.nk-veiled-copy) {
    position: absolute;
    inset: 0;
  }

  .face :global(.nk-bar) {
    display: inline-block;
    height: 0.56em;
    margin-right: 0.32em;
    border-radius: 999px;
    background: currentColor;
    opacity: 0.26;
    vertical-align: baseline;
  }

  .fc::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: var(--nk-radius-compact);
    background: var(--nk-base, rgb(9 9 11));
    opacity: var(--fog, 0);
    pointer-events: none;
  }

  .body {
    position: relative;
  }

  .face {
    max-height: 280px;
    overflow: hidden;
    border-radius: var(--nk-radius-compact);
    transition: opacity 400ms ease;
  }

  .fc :global(.shell),
  :global(.nk-flyer .shell) {
    backdrop-filter: none !important;
    background: rgb(12 17 26 / 0.97) !important;
  }

  :global(.nk-ghost),
  :global(.nk-ghost *),
  :global(.nk-flyer *) {
    view-transition-name: none !important;
  }

  .overlay {
    position: absolute;
    inset: 0;
    pointer-events: none;
    opacity: var(--fx, 1);
  }

  .above {
    position: absolute;
    inset: 0;
    z-index: 2000;
    pointer-events: none;
  }
</style>
