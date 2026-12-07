<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import { isWideRect, TRASH_AXIS } from "./poses";
  import { placeSignals } from "./signals.svelte";

  let { rect }: { rect: Rect } = $props();

  const MARKS = [30, 21, 14, 7, 0];

  const ends = $derived(isWideRect(rect) ? TRASH_AXIS.wide : TRASH_AXIS.tall);
  const x1 = $derived(rect.x + ends.from[0] * rect.w);
  const y1 = $derived(rect.y + ends.from[1] * rect.h);
  const x2 = $derived(rect.x + ends.to[0] * rect.w);
  const y2 = $derived(rect.y + ends.to[1] * rect.h);
  const length = $derived(Math.hypot(x2 - x1, y2 - y1));
  const degrees = $derived((Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI);
  const shown = $derived(placeSignals.trashRows.length > 0);
</script>

<div
  class="axis"
  class:shown
  style="left:{x1}px;top:{y1}px;width:{length}px;--deg:{degrees}deg;transform:rotate({degrees}deg)"
>
  <i class="line"></i>
  {#each MARKS as mark, i (mark)}
    <span class="mark" style="left:{(i / (MARKS.length - 1)) * 100}%">
      <b></b><em>{mark === 30 ? "30 days" : mark}</em>
    </span>
  {/each}
</div>

<style>
  .axis {
    position: absolute;
    height: 0;
    transform-origin: 0 0;
    opacity: 0;
    transition: opacity 400ms ease;
    pointer-events: none;
  }

  .axis.shown {
    opacity: 1;
  }

  .line {
    position: absolute;
    left: 0;
    top: 0;
    width: 100%;
    height: 1px;
    background: linear-gradient(
      90deg,
      rgb(191 230 246 / 0.34),
      rgb(191 230 246 / 0.34) 70%,
      rgb(240 166 78 / 0.4) 77%,
      rgb(240 166 78 / 0.4)
    );
  }

  .mark {
    position: absolute;
    top: 0;
  }

  .mark b {
    position: absolute;
    left: 0;
    top: -4px;
    width: 1px;
    height: 8px;
    background: rgb(255 255 255 / 0.3);
  }

  .mark em {
    position: absolute;
    left: 0;
    top: 12px;
    font-style: normal;
    font-size: 11px;
    color: rgb(255 255 255 / 0.5);
    transform: translateX(-50%) rotate(calc(var(--deg) * -1));
    white-space: nowrap;
  }
</style>
