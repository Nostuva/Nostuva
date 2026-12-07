<script lang="ts">
  import { untrack } from "svelte";
  import type { Space } from "$lib/db";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { useLayer } from "$lib/runes/layers.svelte";
  import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { backClickHandler } from "$lib/utils";
  import BulkActions from "./BulkActions.svelte";
  import Glyph from "./Glyph.svelte";
  import { hold } from "./hold";
  import Lotus from "./Lotus.svelte";
  import SpaceGlyph from "$lib/components/Spaces/SpaceGlyph.svelte";
  import LotusChip from "./LotusChip.svelte";
  import { lotus } from "./lotusState.svelte";
  import SearchField from "./SearchField.svelte";
  import type { SearchModel } from "./search.svelte";
  import {
    foldDockSearch,
    revealDockSearch,
    shellUi,
    togglePanel,
  } from "./panelState.svelte";
  import type { ShellContext } from "./types";

  let {
    context,
    scope,
    grid,
    search,
    onNote,
  }: {
    context: ShellContext;
    scope: Space | null;
    grid: MemoryGrid;
    search: SearchModel;
    onNote: () => void;
  } = $props();

  const ios = getOsType() === "ios";
  const selecting = $derived(grid.selection.active);
  const open = $derived((shellUi.searchOpen || search.carrying) && !selecting);
  const pinned = $derived(
    selecting ||
      open ||
      search.focused ||
      shellUi.panel !== null ||
      shellUi.lift > 0,
  );
  const away = $derived(shellUi.hidden && !pinned);
  const view = $derived(lotus.view);
  const queryActive = $derived(search.text.length > 0);

  $effect(() => {
    shellUi.dockAway = away;
    return () => {
      shellUi.dockAway = false;
    };
  });

  $effect(() => {
    untrack(() => (shellUi.docks += 1));
    return () => untrack(() => (shellUi.docks -= 1));
  });

  $effect(() => {
    if (selecting) untrack(() => foldDockSearch(search));
  });

  useLayer(
    "menu",
    () => open,
    () => {
      search.blur();
      foldDockSearch(search);
    },
  );

  function openSearch() {
    revealDockSearch();
    search.focus();
  }
</script>

<nav
  class="dock"
  aria-label="Library"
  data-dock
  data-away={away}
  data-select={selecting}
  data-search={open}
  data-ios-keyboard={ios && shellUi.lift > 0}
  style:--lift="{shellUi.lift}px"
>
  <div class="rest" inert={selecting || open}>
    {#if context.kind === "space"}
      <a
        href="/"
        class="slot lead"
        data-lotus-anchor
        aria-label="Back to the library"
        onclick={backClickHandler("/")}
      >
        <Glyph name="arrowLeft" size={24} />
        <span class="scope-glyph"
          ><SpaceGlyph space={context.space} size={11} /></span
        >
      </a>
    {:else}
      <button
        type="button"
        class="slot lead"
        data-lotus-anchor
        data-panel-anchor="lotus"
        aria-label={view.description
          ? `Nostuva. ${view.description}`
          : "Nostuva"}
        aria-haspopup="dialog"
        aria-pressed={shellUi.panel === "lotus"}
        onclick={() => togglePanel("lotus")}
      >
        <Lotus size={28} />
      </button>
    {/if}

    <button
      type="button"
      class="plus"
      data-panel-anchor="capture"
      aria-label="Add"
      aria-haspopup="dialog"
      aria-pressed={shellUi.panel === "capture"}
      {@attach hold(onNote)}
      onclick={() => togglePanel("capture")}
    >
      <Glyph name="plus" size={26} />
    </button>

    <button
      type="button"
      class="slot find"
      data-active={queryActive}
      aria-label={queryActive ? "Search, a query is active" : "Search"}
      onclick={openSearch}
    >
      <Glyph name="search" size={24} />
      {#if queryActive}<i class="query-dot" aria-hidden="true"></i>{/if}
    </button>

    <div class="chip-slot">
      <LotusChip chip={view.chip} surface="dock" />
    </div>
  </div>

  <div class="finder" inert={!open}>
    <SearchField model={search} surface="dock" {context} {scope} {grid} />
  </div>

  <div class="bulk" inert={!selecting}>
    <BulkActions
      selection={grid.selection}
      onSelectAll={() => grid.selection.selectAll(grid.visualOrder())}
      surface="dock"
    />
  </div>
</nav>

<style>
  .dock {
    --ease: cubic-bezier(0.2, 0.8, 0.2, 1);
    position: fixed;
    z-index: 50;
    left: 22px;
    right: 22px;
    bottom: calc(var(--app-safe-area-bottom) + 8px);
    height: 56px;
    border: 1px solid var(--nk-hairline);
    border-radius: 28px;
    background: var(--nk-surface);
    box-shadow: 0 14px 32px -10px rgb(0 0 0 / 0.85);
    transform: translateY(
      calc(max(0px, var(--lift, 0px) - var(--app-safe-area-bottom)) * -1)
    );
    transition:
      transform 260ms var(--ease),
      opacity 200ms ease;
    touch-action: manipulation;
  }

  /* WKWebView pans fixed chrome; retain safe-area clearance above its floating accessory. */
  .dock[data-ios-keyboard="true"] {
    transform: translateY(
      calc((var(--lift) - var(--ios-viewport-offset-top, 0px)) * -1)
    );
  }

  .dock[data-away="true"] {
    opacity: 0;
    pointer-events: none;
    transform: translateY(calc(100% + 28px + var(--app-safe-area-bottom)));
  }

  .rest,
  .finder,
  .bulk {
    position: absolute;
    inset: 0;
  }

  .rest {
    display: grid;
    grid-template-columns: 1fr 64px 1fr;
    align-items: center;
    transition:
      opacity 200ms ease,
      transform 240ms var(--ease);
  }

  .bulk {
    opacity: 0;
    transform: scale(0.96);
    pointer-events: none;
    transition:
      opacity 200ms ease,
      transform 240ms var(--ease);
  }

  .dock[data-select="true"] .rest {
    opacity: 0;
    transform: scale(0.96);
    pointer-events: none;
  }

  .dock[data-select="true"] .bulk {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }

  .slot {
    position: relative;
    display: grid;
    box-sizing: border-box;
    width: 100%;
    min-width: 48px;
    height: 56px;
    place-items: center;
    isolation: isolate;
    color: rgb(255 255 255 / 0.85);
    transition:
      opacity 160ms ease,
      transform 240ms var(--ease);
  }

  .slot::before {
    content: "";
    position: absolute;
    inset: 4px calc(50% - 24px);
    z-index: -1;
    border-radius: 9999px;
    transition: background-color 120ms;
  }

  .slot:active::before,
  .slot[aria-pressed="true"]::before {
    background: rgb(255 255 255 / 0.1);
  }

  .slot:focus-visible {
    outline: none;
  }

  .slot:focus-visible::before {
    outline: 2px solid var(--nk-cyan);
  }

  .lead {
    grid-column: 1;
  }

  .find {
    grid-column: 3;
  }

  .find[data-active="true"] {
    color: var(--nk-cyan);
  }

  .plus {
    position: relative;
    grid-column: 2;
    justify-self: center;
    display: grid;
    width: 60px;
    height: 60px;
    place-items: center;
    margin-top: -18px;
    border-radius: 9999px;
    background: var(--nk-cyan);
    color: #06121a;
    box-shadow:
      0 0 0 5px var(--nk-base),
      0 12px 24px -8px rgb(127 208 240 / 0.55);
    transition:
      opacity 160ms ease,
      transform 240ms var(--ease),
      background-color 120ms;
  }

  .plus :global(svg) {
    stroke-width: 2.2;
  }

  .plus:active,
  .plus[aria-pressed="true"] {
    background: var(--nk-cyan-soft);
  }

  .plus:focus-visible {
    outline: 2px solid var(--nk-cyan-soft);
    outline-offset: 7px;
  }

  .chip-slot {
    position: absolute;
    top: -48px;
    left: calc((100% - 64px) / 4);
    translate: -50% 0;
    display: flex;
    justify-content: center;
    transition: opacity 160ms ease;
  }

  .finder {
    opacity: 0;
    pointer-events: none;
    transition: opacity 160ms ease;
  }

  .dock[data-search="true"] .finder {
    opacity: 1;
    pointer-events: auto;
    transition: opacity 200ms ease 60ms;
  }

  .finder :global(.inner) {
    transform: translateX(36px);
    transition: transform 240ms var(--ease);
  }

  .dock[data-search="true"] .finder :global(.inner) {
    transform: none;
  }

  .dock[data-search="true"] .lead {
    opacity: 0;
    transform: translateX(-18px) scale(0.88);
  }

  .dock[data-search="true"] .plus {
    opacity: 0;
    transform: translateY(12px) scale(0.7);
  }

  .dock[data-search="true"] .chip-slot {
    opacity: 0;
  }

  .dock[data-search="true"] .find {
    opacity: 0;
    transform: translateX(calc((100vw - 46px) * -0.75 + 15.5px));
    transition:
      opacity 120ms ease 130ms,
      transform 240ms var(--ease);
  }

  .scope-glyph {
    position: absolute;
    top: 8px;
    right: calc(50% - 20px);
    display: grid;
    min-width: 16px;
    height: 16px;
    place-items: center;
    border-radius: 6px;
    background: var(--nk-base);
  }

  .query-dot {
    position: absolute;
    top: 15px;
    right: calc(50% - 17px);
    width: 7px;
    height: 7px;
    border-radius: 9999px;
    background: var(--nk-cyan);
    box-shadow: 0 0 0 2px var(--nk-base);
  }

  @media (prefers-reduced-motion: reduce) {
    .dock,
    .rest,
    .finder,
    .bulk,
    .slot,
    .plus,
    .chip-slot {
      transition-duration: 1ms;
      transition-delay: 0s;
    }

    .dock[data-search="true"] .lead,
    .dock[data-search="true"] .plus,
    .dock[data-search="true"] .find {
      transform: none;
      transition-delay: 0s;
    }

    .dock[data-search="true"] .find,
    .dock[data-search="true"] .finder {
      transition-duration: 1ms;
      transition-delay: 0s;
    }

    .finder :global(.inner) {
      transform: none;
      transition-duration: 1ms;
    }
  }
</style>
