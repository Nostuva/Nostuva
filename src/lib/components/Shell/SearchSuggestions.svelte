<script lang="ts">
  import { palette } from "../Palette/paletteState.svelte";
  import Row from "../Palette/Row.svelte";
  import Results from "../Palette/Results.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { search } from "./search.svelte";

  let { surface, local = false }: { surface: "row" | "dock"; local?: boolean } =
    $props();

  useLayer(
    "menu",
    () => search.panel,
    () => palette.closePalette(),
  );
</script>

{#if !local && (search.panel || palette.goTo.length > 0)}
  <div
    class="goto"
    data-surface={surface}
    data-commands={search.panel}
    role="presentation"
    onmousedown={event => event.preventDefault()}
  >
    {#if search.panel}
      <Results />
    {:else}
      <h3 class="nk-label title">Go to</h3>
      <ul id="search-popup" class="rows" role="listbox" aria-label="Go to">
        {#each palette.goTo as entry, position (entry.id)}
          <Row
            {entry}
            index={position}
            active={search.cursor === position}
            takesEnter={position === 0 &&
              search.cursor < 0 &&
              entry.strong &&
              entry.kind !== "action"}
          />
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .goto {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 5;
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
    background: #0f141c;
    padding: 4px 6px 6px;
    box-shadow: 0 18px 44px -12px rgb(0 0 0 / 0.75);
    animation: rise 160ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .goto[data-surface="row"] {
    top: calc(100% + 8px);
  }

  .goto[data-surface="dock"] {
    bottom: calc(100% + 10px + var(--shell-tokens-height, 0px));
    --search-results-height: min(
      calc(
        var(--app-usable-viewport-height, 100dvh) -
          var(--shell-stack-bottom, 72px) - 72px
      ),
      460px
    );
  }

  .title {
    margin: 6px 8px 2px;
  }

  .rows {
    margin: 0;
    padding: 0;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .goto {
      animation: none;
    }
  }
</style>
