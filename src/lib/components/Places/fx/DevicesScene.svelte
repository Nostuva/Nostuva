<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import { lightSpots, type Light } from "./poses";
  import { placeSignals } from "./signals.svelte";

  let {
    rect,
    selfName,
    selfNote,
    lights,
    offWifi,
  }: {
    rect: Rect;
    selfName: string;
    selfNote: string;
    lights: Light[];
    offWifi: boolean;
  } = $props();

  const TICKS = Array.from({ length: 24 }, (_, i) => i);

  const spots = $derived(lightSpots(rect, lights.length));
  const px = (p: readonly number[]) => ({ x: p[0] * rect.w, y: p[1] * rect.h });
  const me = $derived(px(spots.self));
  const placed = $derived(
    lights.map((light, i) => ({
      ...light,
      ...px(spots.others[i]),
      dim: light.relayed && offWifi,
    })),
  );
  const reach = $derived(Math.hypot(rect.w, rect.h) * 0.9);
  const focus = $derived(placeSignals.deviceFocus);
  const words = $derived(Math.min(24, placeSignals.phraseWords));
  const recovery = $derived(focus === "recovery" || words > 0);
  const hot = (id: string) =>
    focus === id || (focus === "recovery" && id === "self");
  const faded = (id: string) =>
    !!focus &&
    focus !== "conflict" &&
    !hot(id) &&
    !(focus !== "recovery" && id === "self");
</script>

<div
  class="wrap"
  style="left:{rect.x}px;top:{rect.y}px;width:{rect.w}px;height:{rect.h}px"
>
  <svg width={rect.w} height={rect.h} viewBox="0 0 {rect.w} {rect.h}">
    {#each placed as light (light.id)}
      <line
        x1={me.x}
        y1={me.y}
        x2={light.x}
        y2={light.y}
        class="path"
        class:long={light.relayed}
        class:dim={light.dim}
        class:hot={hot(light.id)}
        class:off={!!focus &&
          focus !== "conflict" &&
          !hot(light.id) &&
          focus !== "recovery"}
      />
    {/each}
  </svg>
  {#key placeSignals.syncAt}
    {#if placeSignals.syncAt > 0}
      <i
        class="wave"
        class:weak={offWifi}
        style="left:{me.x - reach / 2}px;top:{me.y -
          reach / 2}px;width:{reach}px;height:{reach}px"
      ></i>
    {/if}
  {/key}
  <div
    class="light self"
    class:hot={hot("self")}
    class:off={faded("self")}
    style="left:{me.x}px;top:{me.y}px"
  >
    <i class="halo"></i>
    <i class="core"></i>
    <ul class="ticks" class:show={recovery} aria-hidden="true">
      {#each TICKS as tick (tick)}
        <li class:lit={tick < words} style="--a:{tick * 15}deg"></li>
      {/each}
    </ul>
    <span class="name">{selfName}</span>
    <span class="note">{selfNote}</span>
  </div>
  {#each placed as light (light.id)}
    <div
      class="light"
      class:dim={light.dim}
      class:hot={hot(light.id)}
      class:off={faded(light.id)}
      style="left:{light.x}px;top:{light.y}px"
    >
      <i class="halo"></i>
      <i class="core"></i>
      <span class="name">{light.name}</span>
      <span class="note">{light.note}</span>
    </div>
  {/each}
</div>

<style>
  .wrap {
    position: absolute;
    pointer-events: none;
  }

  svg {
    position: absolute;
    inset: 0;
  }

  .path {
    stroke: rgb(191 230 246 / 0.28);
    stroke-width: 1;
    stroke-dasharray: 2 7;
    transition: opacity 400ms ease;
  }

  .path.long.dim {
    opacity: 0.18;
  }

  .path.hot {
    stroke: rgb(191 230 246 / 0.8);
    stroke-width: 1.5;
    stroke-dasharray: 3 6;
    animation: flow 1.4s linear infinite;
  }

  .path.off {
    opacity: 0.12;
  }

  @keyframes flow {
    to {
      stroke-dashoffset: -18;
    }
  }

  .light {
    position: absolute;
    width: 0;
    height: 0;
    transition: opacity 400ms ease;
  }

  .light.dim {
    opacity: 0.5;
  }

  .light.off {
    opacity: 0.4;
  }

  .light.hot .halo {
    border-color: rgb(191 230 246 / 0.6);
    transform: scale(1.35);
    animation: none;
  }

  .light.hot .name {
    color: #fff;
  }

  .light.hot .core {
    box-shadow: 0 0 22px 6px rgb(191 230 246 / 0.7);
  }

  .ticks {
    position: absolute;
    left: 0;
    top: 0;
    width: 0;
    height: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    opacity: 0;
    transition: opacity 300ms ease;
  }

  .ticks.show {
    opacity: 1;
  }

  .ticks li {
    position: absolute;
    left: -1px;
    top: -52px;
    width: 2px;
    height: 7px;
    border-radius: 1px;
    background: rgb(255 255 255 / 0.2);
    transform: rotate(var(--a));
    transform-origin: 1px 52px;
    transition: background 220ms ease;
  }

  .ticks li.lit {
    background: var(--nk-cyan);
    box-shadow: 0 0 6px rgb(127 208 240 / 0.8);
  }

  .wave {
    position: absolute;
    border-radius: 50%;
    border: 1.5px solid rgb(127 208 240 / 0.7);
    opacity: 0;
    animation: wave 2.6s cubic-bezier(0.2, 0.6, 0.3, 1);
  }

  .wave.weak {
    border-color: rgb(127 208 240 / 0.25);
    animation-duration: 1.2s;
  }

  @keyframes wave {
    from {
      opacity: 0.9;
      transform: scale(0.02);
    }
    to {
      opacity: 0;
      transform: scale(1);
    }
  }

  .core {
    position: absolute;
    left: -5px;
    top: -5px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: rgb(235 245 250);
    box-shadow: 0 0 14px 2px rgb(191 230 246 / 0.55);
  }

  .self .core {
    left: -7px;
    top: -7px;
    width: 14px;
    height: 14px;
    background: var(--nk-cyan);
    box-shadow: 0 0 22px 5px rgb(127 208 240 / 0.55);
  }

  .halo {
    position: absolute;
    left: -34px;
    top: -34px;
    width: 68px;
    height: 68px;
    border-radius: 50%;
    border: 1px solid rgb(191 230 246 / 0.18);
    animation: breathe 5s ease-in-out infinite;
  }

  @keyframes breathe {
    50% {
      transform: scale(1.18);
      opacity: 0.4;
    }
  }

  .name,
  .note {
    position: absolute;
    left: 0;
    transform: translateX(-50%);
    white-space: nowrap;
    text-align: center;
  }

  .name {
    top: 20px;
    font-family: var(--font-serif);
    font-size: 15px;
    color: rgb(255 255 255 / 0.9);
  }

  .note {
    top: 42px;
    font-size: 11.5px;
    color: rgb(255 255 255 / 0.55);
  }

  @media (prefers-reduced-motion: reduce) {
    .halo,
    .wave,
    .path.hot {
      animation: none;
    }
  }
</style>
