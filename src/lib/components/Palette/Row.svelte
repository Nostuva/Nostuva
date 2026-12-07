<script lang="ts">
  import Glyph from "../Shell/Glyph.svelte";
  import type { Entry } from "$lib/search/commands";
  import { palette } from "./paletteState.svelte";
  import Toggle from "./Toggle.svelte";

  let {
    entry,
    index,
    active,
    takesEnter = false,
  }: {
    entry: Entry;
    index: number;
    active: boolean;
    takesEnter?: boolean;
  } = $props();

  const current = $derived(palette.isCurrent(entry));
  const on = $derived(entry.toggle ? palette.isOn(entry) : false);
  const description = $derived(
    entry.toggle
      ? `${entry.label}, ${entry.meta}, ${on ? "on" : "off"}`
      : entry.meta
        ? `${entry.label}, ${entry.meta}`
        : entry.label,
  );

  function keepFocus(event: Event) {
    event.preventDefault();
  }
</script>

<li class="row" class:active data-kind={entry.kind}>
  <button
    type="button"
    id="palette-item-{index}"
    role="option"
    aria-selected={active}
    aria-label={current ? `${description}, current` : description}
    tabindex="-1"
    class="main"
    onmousedown={keepFocus}
    onclick={() => palette.run(entry)}
  >
    <span class="lead">
      {#if entry.mark}
        <span class="mark" aria-hidden="true">{entry.mark}</span>
      {:else}
        <Glyph name={entry.glyph} size={17} />
      {/if}
    </span>
    <span class="label">{entry.label}</span>
    {#if entry.meta}
      <span class="meta">{entry.meta}</span>
    {/if}
    {#if current}
      <Glyph name="check" size={16} class="text-(--nk-cyan)" />
    {/if}
    {#if takesEnter}
      <kbd class="enter" aria-hidden="true">↵</kbd>
    {/if}
    {#if entry.toggle}
      <Toggle {on} />
    {/if}
  </button>
  {#if entry.kind === "setting"}
    <button
      type="button"
      tabindex="-1"
      class="open"
      aria-label="Open {entry.label}"
      onmousedown={keepFocus}
      onclick={() => palette.openSetting(entry)}
    >
      <Glyph name="chevronRight" size={16} />
    </button>
  {/if}
</li>

<style>
  .row {
    display: flex;
    align-items: stretch;
    border-radius: 10px;
    list-style: none;
    transition: background-color 120ms;
  }

  .row:hover {
    background: rgb(255 255 255 / 0.05);
  }

  .row.active {
    background: rgb(127 208 240 / 0.1);
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.38);
  }

  .main {
    display: flex;
    min-width: 0;
    min-height: 40px;
    flex: 1;
    align-items: center;
    gap: 10px;
    border-radius: 10px;
    padding: 0 10px;
    text-align: left;
    font-size: 14px;
    color: rgb(255 255 255 / 0.9);
  }

  @media (pointer: coarse) {
    .main {
      min-height: 46px;
    }
  }

  .lead {
    display: grid;
    width: 18px;
    flex: none;
    place-items: center;
    color: rgb(255 255 255 / 0.55);
  }

  .mark {
    min-width: 17px;
    font-size: 15px;
    line-height: 1;
    text-align: center;
  }

  .label {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    flex: none;
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  .enter {
    flex: none;
    border: 1px solid rgb(255 255 255 / 0.16);
    border-radius: 5px;
    padding: 0 5px;
    font: inherit;
    font-size: 11px;
    color: rgb(255 255 255 / 0.55);
  }

  .open {
    display: grid;
    width: 36px;
    flex: none;
    place-items: center;
    border-radius: 10px;
    color: rgb(255 255 255 / 0.5);
  }

  .open:hover {
    background: rgb(255 255 255 / 0.07);
    color: white;
  }

  .main:focus-visible,
  .open:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .row {
      transition-duration: 1ms;
    }
  }
</style>
