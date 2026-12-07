<script lang="ts">
  import { useLayer } from "$lib/runes/layers.svelte";
  import { search } from "../Shell/search.svelte";
  import { palette } from "./paletteState.svelte";
  import OverlayField from "./OverlayField.svelte";
  import Results from "./Results.svelte";

  let { phone, own = false }: { phone: boolean; own?: boolean } = $props();

  useLayer(
    "menu",
    () => search.panel,
    () => palette.closePalette(),
  );
</script>

{#if search.panel}
  <div
    class="scrim"
    role="presentation"
    onmousedown={event => event.preventDefault()}
    onclick={() => palette.closePalette()}
  ></div>
  <div
    class="palette"
    data-phone={phone}
    data-own={own}
    data-mode={search.commands ? "commands" : "everything"}
    role={own ? "dialog" : undefined}
    aria-modal={own ? "true" : undefined}
    aria-label={own ? "Search" : undefined}
  >
    {#if own}
      <OverlayField {phone} />
    {/if}
    {#if !search.passwordMode}
      <Results />
    {/if}
    {#if !phone && !search.passwordMode}
      <p class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> move</span>
        <span><kbd>Enter</kbd> go</span>
        <span><kbd>Esc</kbd> close</span>
        <span><kbd>&gt;</kbd> commands</span>
      </p>
    {/if}
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: rgb(4 5 8 / 0.5);
    animation: fade 180ms ease;
  }

  .palette {
    position: fixed;
    z-index: 60;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--nk-hairline);
    border-radius: 16px;
    background: #0c121b;
    box-shadow: 0 28px 70px -14px rgb(0 0 0 / 0.8);
    animation: rise 200ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .palette[data-phone="false"] {
    top: 60px;
    left: 50%;
    width: min(600px, calc(100vw - 32px));
    translate: -50% 0;
  }

  .palette[data-phone="true"] {
    left: 22px;
    right: 22px;
    bottom: calc(
      var(--shell-stack-bottom, 72px) + var(--shell-tokens-height, 0px) + 6px
    );
    transform-origin: bottom center;
    animation-name: rise-from-dock;
  }

  .palette[data-own="true"][data-phone="true"] {
    top: calc(var(--app-safe-area-top, 0px) + 12px);
    right: 12px;
    bottom: auto;
    left: 12px;
    transform-origin: top center;
    animation-name: rise;
  }

  .palette[data-phone="true"] {
    --search-results-height: min(
      calc(
        var(--app-usable-viewport-height, 100dvh) -
          var(--shell-stack-bottom, 72px) - 72px
      ),
      460px
    );
  }

  .palette[data-own="true"][data-phone="true"] {
    --search-results-height: min(
      calc(
        var(--app-visible-height, 100dvh) - var(--app-safe-area-top, 0px) - 88px
      ),
      460px
    );
  }

  .keys {
    display: none;
    gap: 16px;
    margin: 0;
    border-top: 1px solid rgb(150 190 220 / 0.12);
    padding: 8px 14px;
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  @media (hover: hover) and (pointer: fine) {
    .keys {
      display: flex;
    }
  }

  kbd {
    margin-right: 5px;
    border: 1px solid rgb(255 255 255 / 0.16);
    border-radius: 5px;
    padding: 1px 5px;
    font: inherit;
    color: rgb(255 255 255 / 0.62);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }

  @keyframes rise-from-dock {
    from {
      opacity: 0;
      transform: translateY(14px) scale(0.98);
    }
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .scrim,
    .palette {
      animation: none;
    }
  }
</style>
