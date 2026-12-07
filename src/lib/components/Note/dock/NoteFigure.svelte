<script lang="ts">
  import { icons } from "./icons";
  import { noteChrome } from "../noteChrome.svelte";
  import { countParts } from "../writingSpace";
  import { writingSpace } from "../writingSpace.svelte";
  import { saveLabel } from "./status";

  interface Props {
    showCount: boolean;
    hidden: boolean;
    onToggle: () => void;
  }

  let { showCount, hidden, onToggle }: Props = $props();

  const FAILED_UNIT = "unsaved";

  const parts = $derived(countParts(writingSpace.countMode, noteChrome.counts));
  const failed = $derived(writingSpace.saveState === "failed");
  const label = $derived(
    parts ? `${parts.figure} ${parts.unit}` : "Show count",
  );
</script>

<div class="status-row">
  {#if showCount}
    <button
      type="button"
      class="figure"
      class:failed
      aria-label={label}
      data-state={writingSpace.saveState}
      onmousedown={event => event.preventDefault()}
      onclick={() => writingSpace.rotateCount()}
    >
      <span class="sr-only" role="status"
        >{saveLabel(writingSpace.saveState)}</span
      >
      <span
        class="dot"
        class:failure-dot={failed}
        class:pulse={!failed && writingSpace.savePulse}
        class:idle={!failed && !writingSpace.savePulse}
        aria-hidden="true"
      ></span>
      {#if parts}
        <span class="number">{failed ? FAILED_UNIT : parts.figure}</span>
        <span class="unit">{failed ? "" : parts.shortUnit}</span>
      {:else}
        <span class="ring" aria-hidden="true"></span>
      {/if}
    </button>
  {/if}
  <button
    type="button"
    class="toggle"
    aria-label={hidden ? "Show toolbar" : "Hide toolbar"}
    data-dock-toggle
    onmousedown={event => event.preventDefault()}
    onclick={onToggle}
  >
    {@html hidden ? icons.dockRestore : icons.dockMinimize}
  </button>
</div>

<style>
  .status-row {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    height: var(--status-row, 32px);
    padding-inline: 4px;
  }

  .toggle {
    position: relative;
    z-index: 3;
    display: grid;
    place-items: center;
    width: 26px;
    height: 32px;
    border-radius: 999px;
    color: rgb(255 255 255 / 0.5);
    -webkit-tap-highlight-color: transparent;
  }

  .toggle::before {
    content: "";
    position: absolute;
    inset: -6px -9px;
  }

  .toggle :global(svg) {
    width: 16px;
    height: 16px;
  }

  .toggle:active {
    color: rgb(255 255 255 / 0.8);
  }

  .toggle:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  .figure {
    position: relative;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding-inline: 8px;
    border-radius: 999px;
    background: rgb(6 8 12 / 0.78);
    color: rgb(255 255 255 / 0.5);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
    line-height: 1;
    white-space: nowrap;
    -webkit-tap-highlight-color: transparent;
    -webkit-user-select: none;
    user-select: none;
  }

  .figure::before {
    content: "";
    position: absolute;
    inset: -11px 0 -11px -6px;
  }

  .figure.failed {
    color: #fca5a5;
  }

  .unit {
    color: rgb(255 255 255 / 0.46);
  }

  .figure:active {
    color: rgb(255 255 255 / 0.8);
  }

  .figure:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--nk-cyan);
  }

  .failure-dot {
    background: #fca5a5;
  }

  .idle {
    opacity: 0;
  }

  .pulse {
    animation: pulse 1100ms ease-in-out infinite;
  }

  .ring {
    width: 10px;
    height: 10px;
    border: 1.5px solid rgb(255 255 255 / 0.42);
    border-radius: 999px;
  }

  @keyframes pulse {
    50% {
      opacity: 0.25;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
</style>
