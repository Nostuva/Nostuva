<script lang="ts">
  import { motionMs } from "./motion";
  import type { LotusChip } from "./lotusView";
  import { openNeed } from "./openNeed";

  let { chip, surface }: { chip: LotusChip | null; surface: "row" | "dock" } =
    $props();

  function kindle(_node: Element, { ms = 220 }: { ms?: number } = {}) {
    const sign = surface === "row" ? "X" : "Y";
    return {
      duration: motionMs(ms),
      css: (t: number) =>
        `opacity: ${t}; transform: translate${sign}(${(1 - t) * 8}px) scale(${0.9 + 0.1 * t})`,
    };
  }
</script>

{#if chip}
  <button
    type="button"
    class="chip"
    data-surface={surface}
    data-need={chip.need.id}
    aria-label={`${chip.need.sentence}. Open ${chip.need.opens}`}
    transition:kindle
    onclick={() => openNeed(chip.need)}
  >
    <span class="face"
      >{chip.label}{#if chip.extra > 0}<b>+{chip.extra}</b>{/if}</span
    >
  </button>
{/if}

<style>
  .chip {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    min-width: 44px;
    height: 44px;
    padding: 0 2px;
    color: #1d1304;
  }

  .face {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: 9999px;
    background: var(--nk-amber);
    padding: 2px 9px;
    font-size: 11.5px;
    font-weight: 600;
    line-height: 17px;
    white-space: nowrap;
    box-shadow:
      0 0 0 2px var(--nk-base),
      0 8px 16px -8px rgb(240 166 78 / 0.55);
    transition: background-color 120ms;
  }

  .chip:hover .face {
    background: var(--nk-amber-deep);
  }

  .chip:focus-visible {
    outline: none;
  }

  .chip:focus-visible .face {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 3px;
  }

  b {
    font-weight: 600;
    opacity: 0.68;
  }
</style>
