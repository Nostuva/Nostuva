<script lang="ts">
  import LotusOutline from "../Lotus/LotusOutline.svelte";
  import { lotus } from "./lotusState.svelte";

  let { size = 24, colour = null }: { size?: number; colour?: string | null } =
    $props();

  const view = $derived(lotus.view);
  const ringSize = $derived(size + 12);
  const radius = $derived(ringSize / 2 - 1);
</script>

<span
  class="pulse"
  data-ember={view.ember}
  data-working={view.working}
  style:--lotus-ink={colour}
>
  <span class="glow" aria-hidden="true"></span>
  <LotusOutline {size} trace={view.working} />
  <svg
    class="ring"
    width={ringSize}
    height={ringSize}
    viewBox="0 0 {ringSize} {ringSize}"
    aria-hidden="true"
  >
    <circle class="track" cx={ringSize / 2} cy={ringSize / 2} r={radius} />
    {#if view.progress !== null}
      <circle
        class="arc"
        cx={ringSize / 2}
        cy={ringSize / 2}
        r={radius}
        pathLength="1"
        stroke-dasharray="{view.progress} 1"
      />
    {/if}
  </svg>
  {#if view.dot}<i class="dot" aria-hidden="true"></i>{/if}
</span>

<style>
  .pulse {
    --lotus-light: var(--nk-cyan-soft);
    --lotus-weight: 14px;
    position: relative;
    display: grid;
    place-items: center;
    isolation: isolate;
    color: var(--lotus-ink, rgb(255 255 255 / 0.85));
    transition: color 360ms ease;
  }

  .pulse[data-ember="true"] {
    --lotus-light: color-mix(in oklab, var(--nk-amber), white 45%);
    --lotus-weight: 22px;
    --lotus-dim: 0.62;
    color: var(--nk-amber);
  }

  .glow {
    position: absolute;
    z-index: -1;
    inset: -70%;
    border-radius: 9999px;
    background: radial-gradient(
      closest-side,
      rgb(240 166 78 / 0.5),
      rgb(240 166 78 / 0.16) 55%,
      transparent 74%
    );
    opacity: 0;
    transform: scale(0.9);
    transition: opacity 600ms ease;
    pointer-events: none;
  }

  .pulse[data-ember="true"] .glow {
    opacity: 1;
    animation: ember 4s ease-in-out infinite;
  }

  @keyframes ember {
    0%,
    100% {
      opacity: 0.5;
      transform: scale(0.9);
    }
    50% {
      opacity: 1;
      transform: scale(1.12);
    }
  }

  .ring {
    position: absolute;
    display: none;
    inset: 50% auto auto 50%;
    translate: -50% -50%;
    rotate: -90deg;
    fill: none;
    stroke-width: 1.25;
    pointer-events: none;
  }

  .track {
    stroke: currentColor;
    opacity: 0.28;
  }

  .arc {
    stroke: var(--lotus-light);
    stroke-linecap: round;
  }

  .dot {
    position: absolute;
    top: -3px;
    right: -4px;
    width: 7px;
    height: 7px;
    border-radius: 9999px;
    background: #f87171;
    box-shadow: 0 0 0 2px var(--nk-base);
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse,
    .glow {
      transition-duration: 1ms;
    }

    .pulse[data-ember="true"] .glow {
      animation: none;
      opacity: 0.85;
      transform: scale(1);
    }

    .pulse[data-working="true"] .ring {
      display: block;
    }
  }
</style>
