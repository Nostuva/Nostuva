<script lang="ts">
  import { untrack } from "svelte";
  import type { Space } from "$lib/db";
  import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import BulkActions from "./BulkActions.svelte";
  import Glyph from "./Glyph.svelte";
  import { hold } from "./hold";
  import Lotus from "./Lotus.svelte";
  import LotusChip from "./LotusChip.svelte";
  import { lotus } from "./lotusState.svelte";
  import ScopePill from "./ScopePill.svelte";
  import SearchField from "./SearchField.svelte";
  import type { SearchModel } from "./search.svelte";
  import { shellUi, togglePanel } from "./panelState.svelte";
  import StripGround from "./StripGround.svelte";
  import { trackWidth } from "./trackWidth.svelte";
  import type { ShellContext } from "./types";

  let {
    context,
    scope,
    grid,
    search,
    onNote,
    mac,
  }: {
    context: ShellContext;
    scope: Space | null;
    grid: MemoryGrid;
    search: SearchModel;
    onNote: () => void;
    mac: boolean;
  } = $props();

  let capsule = $state<HTMLElement>();
  let layers = $state<HTMLElement>();

  const selecting = $derived(grid.selection.active);
  const view = $derived(lotus.view);

  $effect(() => {
    untrack(() => (shellUi.titleRows += 1));
    return () => untrack(() => (shellUi.titleRows -= 1));
  });

  trackWidth(
    () => capsule,
    () => layers,
    () => `${search.expanded}|${selecting}|${shellUi.condensed}`,
  );
</script>

<header
  class="bar"
  data-titlebar
  data-platform={mac ? "mac" : "other"}
  data-condensed={shellUi.condensed}
  data-select={selecting}
  data-search={search.expanded}
>
  <StripGround
    condensed={shellUi.condensed}
    drag={mac}
    space={context.kind === "space"}
  />

  <div class="left" inert={search.expanded || selecting}>
    <ScopePill {context} {scope} />
  </div>

  <div class="centre">
    <div bind:this={capsule} class="capsule" data-select={selecting}>
      <div bind:this={layers} class="layers">
        <div class="layer search-layer" inert={selecting}>
          <SearchField model={search} surface="row" {context} {scope} {grid} />
        </div>
        <div class="layer bulk-layer" inert={!selecting}>
          <BulkActions
            selection={grid.selection}
            onSelectAll={() => grid.selection.selectAll(grid.visualOrder())}
            surface="row"
          />
        </div>
      </div>
    </div>
  </div>

  <div class="right" inert={search.expanded || selecting}>
    <button
      type="button"
      class="icon"
      data-panel-anchor="capture"
      aria-haspopup="dialog"
      aria-expanded={shellUi.panel === "capture"}
      aria-label="Add"
      title="Add · hold or right-click for a new note"
      {@attach hold(onNote)}
      onclick={() => togglePanel("capture")}
    >
      <Glyph name="plus" size={20} />
    </button>
    <LotusChip chip={view.chip} surface="row" />
    <button
      type="button"
      class="icon lotus"
      data-lotus-anchor
      data-panel-anchor="lotus"
      aria-haspopup="dialog"
      aria-expanded={shellUi.panel === "lotus"}
      aria-label={view.description ? `Nostuva. ${view.description}` : "Nostuva"}
      onclick={() => togglePanel("lotus")}
    >
      <Lotus size={24} />
    </button>
  </div>
</header>

<style>
  .bar {
    --centre: clamp(220px, calc(100vw - 2 * 190px), 400px);
    --side: 16px;
    position: fixed;
    z-index: 50;
    inset: 0 0 auto 0;
    display: grid;
    height: 48px;
    grid-template-columns: minmax(0, 1fr) var(--centre) minmax(0, 1fr);
    align-items: center;
    -webkit-user-select: none;
    user-select: none;
  }

  .bar[data-platform="mac"] {
    --side: 84px;
  }

  .bar[data-search="true"] {
    --centre: min(760px, calc(100vw - 2 * 150px));
  }

  .bar[data-select="true"] {
    --centre: min(560px, calc(100vw - 2 * 120px));
  }

  .bar[data-condensed="true"][data-search="false"][data-select="false"] {
    --centre: clamp(200px, calc(100vw - 2 * 190px), 340px);
  }

  .left,
  .centre,
  .right {
    position: relative;
    z-index: 1;
    min-width: 0;
    pointer-events: none;
  }

  .left > :global(*),
  .right > :global(*),
  .centre > :global(*) {
    pointer-events: auto;
  }

  .left {
    display: flex;
    align-items: center;
    padding-left: var(--side);
    transition: opacity 180ms ease;
  }

  .left > :global(*),
  .right > :global(*) {
    transition: transform 240ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .bar[data-search="true"] .left,
  .bar[data-select="true"] .left {
    opacity: 0;
  }

  .bar[data-search="true"] .left > :global(*),
  .bar[data-select="true"] .left > :global(*) {
    transform: translateX(-10px);
  }

  .centre {
    display: grid;
    justify-items: stretch;
  }

  .capsule {
    position: relative;
    height: 34px;
    border-radius: 9999px;
    background: var(--nk-surface);
    box-shadow: inset 0 0 0 1px var(--nk-hairline);
    transform-origin: center;
    transition: background-color 140ms;
  }

  .capsule:hover {
    background: var(--nk-surface-hover);
  }

  .bar[data-search="true"] .capsule {
    box-shadow: inset 0 0 0 1px var(--nk-hairline-match);
  }

  .bar[data-search="true"] .capsule:focus-within,
  .capsule:focus-within {
    box-shadow: inset 0 0 0 1.5px var(--nk-cyan);
  }

  .capsule[data-select="true"] {
    background: #1b1d23;
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.35);
  }

  .layers {
    position: relative;
    display: grid;
    height: 100%;
    transform-origin: center;
  }

  .layer {
    grid-area: 1 / 1;
    min-width: 0;
    min-height: 0;
    transition:
      opacity 180ms ease,
      transform 240ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .bulk-layer {
    display: flex;
    align-items: center;
    opacity: 0;
    transform: scale(0.96);
    pointer-events: none;
  }

  .capsule[data-select="true"] .search-layer {
    opacity: 0;
    transform: scale(0.96);
    pointer-events: none;
  }

  .capsule[data-select="true"] .bulk-layer {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }

  .right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    padding-right: 14px;
    transition: opacity 180ms ease;
  }

  .bar[data-search="true"] .right,
  .bar[data-select="true"] .right {
    opacity: 0;
  }

  .bar[data-search="true"] .right > :global(*),
  .bar[data-select="true"] .right > :global(*) {
    transform: translateX(10px);
  }

  .icon {
    position: relative;
    display: grid;
    width: 36px;
    height: 36px;
    flex: none;
    place-items: center;
    border-radius: 10px;
    color: rgb(255 255 255 / 0.85);
  }

  .icon:hover,
  .icon[aria-expanded="true"] {
    background: rgb(255 255 255 / 0.09);
    color: white;
  }

  .icon:focus-visible {
    outline: 2px solid var(--nk-cyan);
  }

  @media (prefers-reduced-motion: reduce) {
    .left,
    .right,
    .left > :global(*),
    .right > :global(*),
    .layer {
      transition-duration: 1ms;
    }
  }
</style>
