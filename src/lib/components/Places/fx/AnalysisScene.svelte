<script lang="ts">
  import { CLUSTER_CENTERS } from "$lib/components/Field/compositions";
  import type { Rect } from "$lib/components/Field/types";
  import { arrivalIsCurrent, placeSignals } from "./signals.svelte";

  let {
    rect,
    clustered,
    pulseAt = undefined,
  }: { rect: Rect; clustered: boolean; pulseAt?: number } = $props();

  const pulse = $derived(pulseAt ?? placeSignals.arrivedAt);

  const radius = $derived(Math.min(rect.w, rect.h) * 0.27);
  const span = $derived(Math.min(rect.w, rect.h) * 0.9);
</script>

{#each CLUSTER_CENTERS as center, i (i)}
  <i
    class="halo"
    class:on={clustered}
    style="left:{rect.x + center[0] * rect.w - radius}px;top:{rect.y +
      center[1] * rect.h -
      radius}px;width:{radius * 2}px;height:{radius * 2}px"
  ></i>
{/each}
{#key pulse}
  {#if arrivalIsCurrent(pulse, performance.now())}
    <i
      class="pulse"
      style="left:{rect.x + rect.w / 2 - span / 2}px;top:{rect.y +
        rect.h / 2 -
        span / 2}px;width:{span}px;height:{span}px"
    ></i>
  {/if}
{/key}

<style>
  .halo {
    position: absolute;
    border-radius: 50%;
    border: 1px solid rgb(127 208 240 / 0.1);
    opacity: 0;
    transform: scale(1.5);
    transition:
      opacity 360ms ease,
      transform 360ms ease;
  }

  .halo.on {
    opacity: 1;
    transform: scale(1);
    transition:
      opacity 900ms ease,
      transform 1100ms cubic-bezier(0.2, 0.8, 0.3, 1);
  }

  .pulse {
    position: absolute;
    border-radius: 50%;
    border: 1.5px solid rgb(191 230 246 / 0.5);
    opacity: 0;
    animation: pulse 1.6s ease-out;
  }

  @keyframes pulse {
    from {
      opacity: 0.8;
      transform: scale(0.15);
    }
    to {
      opacity: 0;
      transform: scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
</style>
