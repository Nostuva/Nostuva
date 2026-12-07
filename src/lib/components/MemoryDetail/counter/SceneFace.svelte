<script lang="ts">
  import type { PixelRect } from "$lib/scene/room/lettering";
  import { digitSize, labelLines } from "$lib/scene/room/lettering";

  interface Props {
    label: PixelRect;
    number: PixelRect;
    text: string;
    labelText: string;
    opacity?: number;
    onactivate?: () => void;
    activateLabel?: string;
  }

  let {
    label,
    number,
    text,
    labelText,
    opacity = 1,
    onactivate,
    activateLabel,
  }: Props = $props();

  const lines = $derived(labelLines(labelText));
  const labelSize = $derived(label.height / (lines.length * 1.18));
  const fontSize = $derived(digitSize(text, number.width, number.height));
</script>

<p
  class="scene-label"
  aria-hidden="true"
  style:left="{label.left}px"
  style:top="{label.top}px"
  style:width="{label.width}px"
  style:height="{label.height}px"
  style:font-size="{labelSize}px"
  style:opacity={opacity * 0.92}
>
  {#each lines as line}<span>{line}</span>{/each}
</p>
<div
  class="scene-number"
  style:left="{number.left}px"
  style:top="{number.top}px"
  style:width="{number.width}px"
  style:height="{number.height}px"
  style:opacity
>
  {#if onactivate}
    <button
      type="button"
      class="face"
      aria-label={activateLabel}
      onclick={onactivate}
    >
      {@render glyphs()}
    </button>
  {:else}
    <p class="face" aria-live="polite">{@render glyphs()}</p>
  {/if}
</div>

{#snippet glyphs()}
  <span class="sr-only">{labelText}: {text}</span>
  <span class="type" aria-hidden="true" style:font-size="{fontSize}px"
    >{text}</span
  >
{/snippet}

<style>
  .scene-label,
  .scene-number {
    position: fixed;
    z-index: 1;
    margin: 0;
    pointer-events: none;
    font-family: "Spectral", Georgia, serif;
    color: #181d20;
    transition: none;
  }

  .scene-label {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: space-between;
    font-weight: 500;
    line-height: 1;
    letter-spacing: 0.3em;
    text-indent: 0.3em;
    text-transform: uppercase;
    white-space: nowrap;
    color: #2a2017;
  }

  .scene-number {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .face {
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    line-height: 1;
    display: block;
    -webkit-tap-highlight-color: transparent;
  }

  button.face {
    pointer-events: auto;
    cursor: pointer;
  }

  button.face:focus-visible {
    outline: 1px solid rgb(24 29 32 / 0.55);
    outline-offset: 0.3rem;
  }

  .type {
    display: block;
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    font-variant-numeric: lining-nums tabular-nums;
    opacity: 0.94;
  }
</style>
