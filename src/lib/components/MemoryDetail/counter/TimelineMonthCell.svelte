<script lang="ts">
  import MonthGlyph from "./MonthGlyph.svelte";
  import type { MonthCell } from "./timeline";

  let { cell }: { cell: MonthCell } = $props();
</script>

<li
  class="cell {cell.state}"
  aria-label={cell.isStart ? `${cell.fullLabel}, start month` : cell.fullLabel}
  aria-current={cell.state === "present" ? "date" : undefined}
>
  <MonthGlyph
    month={cell.month}
    filled={cell.state === "present"}
    class="glyph"
  />
  <span class="lbl" class:target={cell.isTarget} aria-hidden="true"
    >{cell.label}</span
  >
  <span class="dot" aria-hidden="true"></span>
  {#if cell.isStart}
    <span class="caption" aria-hidden="true">START</span>
  {/if}
</li>

<style>
  .cell {
    position: relative;
    flex: none;
    width: var(--cell-width);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(0.3rem * var(--grow));
    padding-top: calc(0.25rem * var(--grow));
    list-style: none;
    contain: layout style;
    color: var(--cream);
  }

  .cell :global(.glyph) {
    width: calc(2rem * var(--grow));
    height: calc(2rem * var(--grow));
  }

  .lbl {
    font-size: calc(0.55rem * var(--grow));
    font-weight: 600;
    letter-spacing: 0.18em;
    line-height: 1.2;
    color: var(--cream-soft);
  }

  .lbl.target {
    color: var(--cream);
    border-bottom: 1.5px solid var(--cream);
    padding-bottom: 2px;
  }

  .dot {
    width: 0.3rem;
    height: 0.3rem;
    border-radius: 50%;
  }

  .caption {
    font-size: calc(0.5rem * var(--grow));
    font-weight: 600;
    letter-spacing: 0.2em;
    line-height: 1;
    color: var(--cream-soft);
  }

  .past {
    color: var(--cream-past);
  }

  .present {
    color: var(--nk-amber);
  }

  .present .lbl {
    color: var(--nk-amber);
    border-bottom: 2px solid var(--nk-amber);
    padding-bottom: 2px;
  }

  .present .dot {
    background: var(--nk-amber);
  }
</style>
