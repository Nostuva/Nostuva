<script lang="ts">
  import type { Snippet } from "svelte";
  import Glyph from "./Glyph.svelte";
  import type { SectionId } from "./lotusLayout";

  let {
    id,
    label,
    total,
    height,
    canExtend,
    extended,
    folded,
    animate,
    onToggle,
    controls,
    persistentControls = false,
    children,
  }: {
    id: SectionId;
    label: string;
    total: number;
    height: number;
    canExtend: boolean;
    extended: boolean;
    folded: boolean;
    animate: boolean;
    onToggle: () => void;
    controls?: Snippet;
    persistentControls?: boolean;
    children: Snippet;
  } = $props();

  const headingId = $props.id();
</script>

<section
  class="section"
  aria-labelledby={headingId}
  data-lotus-section={id}
  data-extended={extended}
  data-folded={folded}
>
  <header class="head">
    <h3 id={headingId} data-focus-heading tabindex="-1">{label}</h3>
    {#if folded}
      <span class="count">{total}</span>
    {:else if canExtend || extended}
      <button
        type="button"
        class="toggle"
        data-extend-toggle={id}
        aria-expanded={extended}
        aria-label={extended
          ? `Show less ${label.toLowerCase()}`
          : `Show all ${total} ${label.toLowerCase()}`}
        onclick={onToggle}
      >
        {extended ? "Show less" : `Show all ${total}`}
        <Glyph name={extended ? "fold" : "unfold"} size={14} />
      </button>
    {/if}
  </header>
  {#if controls && persistentControls}<div class="controls">
      {@render controls()}
    </div>{/if}
  <div class="body" class:animate style:height="{height}px" inert={folded}>
    {#if controls && extended && !persistentControls}
      <div class="controls">{@render controls()}</div>
    {/if}
    <div class="scroller" class:scrolls={extended}>
      {@render children()}
    </div>
  </div>
</section>

<style>
  .section {
    position: relative;
  }

  .head {
    position: relative;
    display: flex;
    height: var(--lotus-header);
    align-items: flex-end;
    justify-content: space-between;
    padding: 0 4px 6px 12px;
  }

  .section:not(:first-of-type) .head::before {
    position: absolute;
    top: 0;
    right: 12px;
    left: 12px;
    height: 1px;
    background: rgb(255 255 255 / 0.07);
    content: "";
  }

  h3:focus-visible {
    border-radius: 6px;
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  h3 {
    font-family: inherit;
    font-size: 12px;
    font-weight: 500;
    line-height: 20px;
    color: rgb(255 255 255 / 0.62);
  }

  .count {
    padding-right: 8px;
    font-size: 12px;
    line-height: 20px;
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.5);
  }

  .toggle {
    position: relative;
    display: inline-flex;
    height: 32px;
    align-items: center;
    gap: 4px;
    margin-bottom: -6px;
    border-radius: 9999px;
    padding: 0 10px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.7);
  }

  .toggle::after {
    position: absolute;
    inset: -8px -6px -4px;
    content: "";
  }

  @media (hover: hover) {
    .toggle:hover {
      background: rgb(255 255 255 / 0.06);
      color: rgb(255 255 255 / 0.92);
    }
  }

  .toggle:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .body {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .body.animate {
    transition: height 280ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .controls {
    flex: none;
    height: var(--lotus-controls);
  }

  .scroller {
    min-height: 0;
    flex: 1;
    overscroll-behavior: contain;
    scrollbar-color: rgb(255 255 255 / 0.25) transparent;
    scrollbar-width: thin;
  }

  .scroller.scrolls {
    overflow-y: auto;
  }
</style>
