<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { plus } from "$icons";

  let {
    percent,
    zoomed,
    onIn,
    onOut,
    onReset,
  }: {
    percent: number;
    zoomed: boolean;
    onIn: () => void;
    onOut: () => void;
    onReset: () => void;
  } = $props();
</script>

<div
  class="zoom-controls"
  class:zoomed
  role="group"
  aria-label="Zoom"
  data-zoom-ui
>
  <button
    type="button"
    class="zoom-btn"
    onclick={onOut}
    disabled={!zoomed}
    aria-label="Zoom out"
    title="Zoom out (-)">−</button
  >
  <button
    type="button"
    class="zoom-btn zoom-readout"
    onclick={onReset}
    disabled={!zoomed}
    aria-label="Fit to screen"
    title="Fit to screen (0)"
  >
    {zoomed ? `${percent}%` : "Fit"}
  </button>
  <button
    type="button"
    class="zoom-btn"
    onclick={onIn}
    aria-label="Zoom in"
    title="Zoom in (+)"
  >
    <Icon icon={plus} class="size-4" />
  </button>
</div>

<style>
  .zoom-controls {
    position: absolute;
    right: 0.75rem;
    bottom: 0.75rem;
    z-index: 20;
    display: flex;
    align-items: center;
    padding: 0.125rem;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 0.75rem;
    background: rgba(16, 16, 20, 0.78);
    opacity: 0;
    pointer-events: none;
    transition: opacity 180ms ease-out;
  }

  .zoom-controls.zoomed,
  .zoom-controls:focus-within {
    opacity: 1;
    pointer-events: auto;
  }

  @media (hover: hover) and (pointer: fine) {
    .zoom-controls {
      opacity: 0.55;
      pointer-events: auto;
    }
    .zoom-controls:hover,
    .zoom-controls.zoomed {
      opacity: 1;
    }
  }

  .zoom-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 2.75rem;
    height: 2.75rem;
    padding: 0 0.4rem;
    border-radius: 0.5rem;
    color: rgba(255, 255, 255, 0.7);
    transition:
      background 140ms,
      color 140ms;
  }
  .zoom-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.08);
    color: #fff;
  }
  .zoom-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .zoom-btn:focus-visible {
    outline: 2px solid var(--nk-cyan, #7fd0f0);
    outline-offset: -2px;
  }
  .zoom-readout {
    min-width: 3.5rem;
    font-size: 0.875rem;
    font-variant-numeric: tabular-nums;
  }

  @media (prefers-reduced-motion: reduce) {
    .zoom-controls,
    .zoom-btn {
      transition: none;
    }
  }
</style>
