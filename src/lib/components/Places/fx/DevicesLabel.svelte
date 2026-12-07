<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import { conflictPair } from "./conflictPair.svelte";
  import { isWideRect } from "./poses";
  import { placeSignals } from "./signals.svelte";

  let { rect }: { rect: Rect } = $props();

  const view = $derived(conflictPair.view);
  const both = $derived(!!(view?.mine && view.theirs));
  const hot = $derived(placeSignals.deviceFocus === "conflict");
  const y = $derived(isWideRect(rect) ? 0.86 : 0.84);
</script>

{#if view && both}
  <p
    class="pair"
    class:hot
    style="left:{rect.x + rect.w * 0.5}px;top:{rect.y + rect.h * y - 112}px"
  >
    {view.headline}
  </p>
{/if}

<style>
  .pair {
    position: absolute;
    margin: 0;
    translate: -50% 0;
    max-width: 80%;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 4px 12px;
    border-radius: 999px;
    font-size: 12px;
    color: rgb(255 255 255 / 0.7);
    background: rgb(11 15 22 / 0.88);
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.3);
    white-space: nowrap;
    transition:
      color 200ms ease,
      box-shadow 200ms ease;
  }

  .pair.hot {
    color: #fff;
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.8);
  }
</style>
