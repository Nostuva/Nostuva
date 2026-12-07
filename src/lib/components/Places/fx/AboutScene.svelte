<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import type { AboutPhase } from "./poses";

  let {
    rect,
    phase,
    version,
    line,
  }: { rect: Rect; phase: AboutPhase; version: string; line: string } =
    $props();

  const d = $derived(Math.min(rect.w, rect.h) * 0.46);
  const cx = $derived(rect.x + rect.w / 2);
  const cy = $derived(rect.y + rect.h / 2);
</script>

<div
  class="orb"
  data-state={phase}
  style="left:{cx - d / 2}px;top:{cy - d / 2}px;width:{d}px;height:{d}px"
>
  <i class="one ring"></i>
  <i class="two ring"></i>
  <div class="core">
    <span class="mark">Nostuva</span>
    {#key version}<strong class="ver">{version}</strong>{/key}
    <span class="line">{line}</span>
  </div>
</div>

<style>
  .orb {
    position: absolute;
    display: grid;
    place-items: center;
    pointer-events: none;
  }

  .core {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 18px 26px;
    border-radius: 28px;
    background: rgb(9 9 11 / 0.7);
  }

  .mark {
    font-size: 11px;
    letter-spacing: 0.18em;
    text-transform: uppercase;
    color: rgb(255 255 255 / 0.55);
  }

  .ver {
    font-family: var(--font-serif);
    font-size: clamp(2rem, 5vw, 3.2rem);
    font-weight: 400;
    line-height: 1.05;
    color: rgb(255 255 255 / 0.92);
    animation: arrive 700ms cubic-bezier(0.2, 0.8, 0.3, 1) both;
  }

  .line {
    font-size: 12.5px;
    color: rgb(255 255 255 / 0.6);
    transition: color 300ms ease;
  }

  .orb[data-state="available"] .line {
    color: var(--nk-cyan);
  }

  .orb[data-state="installing"] .line {
    color: var(--nk-cyan-soft);
  }

  .ring {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: 1px solid rgb(191 230 246 / 0.1);
    transition:
      border-color 400ms ease,
      opacity 400ms ease;
  }

  .ring.two {
    inset: 12%;
    border-color: rgb(191 230 246 / 0.06);
  }

  .orb[data-state="available"] .ring.one {
    border-color: rgb(127 208 240 / 0.4);
    animation: wait 3.2s ease-in-out infinite;
  }

  .orb[data-state="installing"] .ring.one {
    border-color: rgb(127 208 240 / 0.6);
    animation: draw 1.4s ease-in-out infinite;
  }

  .orb[data-state="installing"] .ring.two {
    border-color: rgb(127 208 240 / 0.35);
    animation: draw 1.4s ease-in-out 0.3s infinite;
  }

  .orb[data-state="current"] .ring.one {
    animation: settle 1.6s cubic-bezier(0.2, 0.7, 0.3, 1) 1 both;
  }

  @keyframes wait {
    50% {
      transform: scale(1.05);
      border-color: rgb(127 208 240 / 0.15);
    }
  }

  @keyframes draw {
    0% {
      transform: scale(0.94);
      opacity: 0.2;
    }
    60% {
      opacity: 1;
    }
    100% {
      transform: scale(1.06);
      opacity: 0;
    }
  }

  @keyframes settle {
    from {
      transform: scale(1.18);
      border-color: rgb(127 208 240 / 0.7);
    }
  }

  @keyframes arrive {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ring,
    .ver {
      animation: none !important;
    }
  }
</style>
