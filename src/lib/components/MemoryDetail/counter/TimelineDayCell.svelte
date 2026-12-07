<script lang="ts">
  import type { DayCell } from "./timeline";

  let { cell }: { cell: DayCell } = $props();

  const ariaLabel = $derived.by(() => {
    if (cell.isStart) return `${cell.fullLabel}, start day`;
    if (cell.isTarget) return `${cell.fullLabel}, target day`;
    if (cell.zone === "before-start")
      return `${cell.fullLabel}, before the start`;
    if (cell.zone === "after-target")
      return `${cell.fullLabel}, after the target`;
    return cell.fullLabel;
  });
</script>

<li
  class="cell {cell.state} {cell.zone}"
  aria-label={ariaLabel}
  aria-current={cell.state === "present" ? "date" : undefined}
>
  <span class="num tabular-nums" aria-hidden="true">{cell.day}</span>
  <span class="lbl" class:target={cell.isTarget} aria-hidden="true"
    >{cell.label}</span
  >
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
    gap: calc(0.2rem * var(--grow));
    padding-top: calc(0.25rem * var(--grow));
    list-style: none;
    contain: layout style;
    color: var(--cream);
  }

  .num {
    font-family: var(--font-serif);
    font-weight: 500;
    font-size: calc(1.3rem * var(--grow));
    line-height: 1;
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

  .past {
    color: var(--cream-past);
  }

  .before-start:not(.present),
  .after-target:not(.present) {
    color: var(--cream-out);
  }

  .before-start:not(.present) .lbl,
  .after-target:not(.present) .lbl {
    color: inherit;
  }

  .present {
    color: var(--nk-amber);
  }

  .present .num {
    font-size: calc(1.7rem * var(--grow));
    font-weight: 700;
  }

  .present .lbl {
    color: var(--nk-amber);
    border-bottom: 2px solid var(--nk-amber);
    padding-bottom: 2px;
  }

  .caption {
    font-size: calc(0.5rem * var(--grow));
    font-weight: 600;
    letter-spacing: 0.2em;
    line-height: 1;
    color: var(--cream-soft);
  }
</style>
