<script lang="ts">
  import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { COMMAND_MARK } from "$lib/search/commands";
  import Glyph from "./Glyph.svelte";
  import { search } from "./search.svelte";

  let {
    surface,
    grid,
    onPick,
  }: {
    surface: "row" | "dock";
    grid: MemoryGrid;
    onPick: (query: string) => void;
  } = $props();

  const visible = $derived(search.focused && !search.text && !search.power);
  const recents = $derived(search.recents.slice(0, surface === "row" ? 3 : 2));

  function keepFocus(event: Event) {
    event.preventDefault();
  }

  function startSelecting() {
    search.blur();
    grid.selection.toggleMode();
  }

  function openCommands() {
    search.openPower(true);
  }
</script>

{#if visible}
  <div
    class="line"
    data-surface={surface}
    role="group"
    aria-label="Quick search"
  >
    {#each recents as recent (recent)}
      <button
        type="button"
        class="chip recent"
        onmousedown={keepFocus}
        onclick={() => onPick(recent)}
      >
        {recent}
      </button>
    {/each}
    <button
      type="button"
      class="chip select"
      onmousedown={keepFocus}
      onclick={startSelecting}
    >
      <Glyph name="checklist" size={15} />
      Select
    </button>
    {#if surface === "row"}
      <button
        type="button"
        class="chip hint"
        onmousedown={keepFocus}
        onclick={openCommands}
      >
        <kbd>{COMMAND_MARK}</kbd> commands
      </button>
    {/if}
  </div>
{/if}

<style>
  .line {
    position: absolute;
    left: 50%;
    z-index: 5;
    display: flex;
    max-width: calc(100vw - 24px);
    align-items: center;
    gap: 2px;
    translate: -50% 0;
    border-radius: 9999px;
    background: #15171c;
    padding: 3px;
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.08),
      0 14px 28px -12px rgb(0 0 0 / 0.8);
    animation: line-in 160ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .line[data-surface="row"] {
    top: calc(100% + 8px);
  }

  .line[data-surface="dock"] {
    bottom: calc(100% + 10px);
  }

  .chip {
    display: flex;
    min-width: 0;
    height: 32px;
    align-items: center;
    gap: 6px;
    border-radius: 9999px;
    padding: 0 12px;
    font-size: 13px;
    white-space: nowrap;
    color: rgb(255 255 255 / 0.7);
  }

  .recent {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .line[data-surface="dock"] .recent {
    max-width: 120px;
  }

  .chip:hover,
  .chip:focus-visible {
    background: rgb(255 255 255 / 0.08);
    color: white;
    outline: none;
  }

  .select {
    color: var(--nk-cyan);
  }

  .hint {
    color: rgb(255 255 255 / 0.5);
  }

  .hint kbd {
    margin-right: -2px;
    border: 1px solid rgb(255 255 255 / 0.16);
    border-radius: 5px;
    padding: 0 5px;
    font: inherit;
    font-size: 11px;
    line-height: 17px;
    color: rgb(255 255 255 / 0.6);
  }

  @keyframes line-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .line {
      animation: none;
    }
  }
</style>
