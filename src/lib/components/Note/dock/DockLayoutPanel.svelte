<script lang="ts">
  import {
    MAX_WIDTH,
    minWidthFor,
    TWO_COLUMN_PRESETS,
  } from "../extensions/columns/widths";
  import { sameLayout } from "./commands";
  import NumberField from "../NumberField.svelte";
  import { createEditPreview } from "./editPreview";

  interface Props {
    count: number;
    index: number;
    widths: readonly number[];
    onWidth: (index: number, percent: number) => void;
    onWidths: (widths: readonly number[]) => void;
    onStep: (direction: -1 | 1) => void;
  }

  const TWO_LABELS = ["Equal", "Wide left", "Wide right"];

  let { count, index, widths, onWidth, onWidths, onStep }: Props = $props();

  const equal = $derived(
    widths.every(value => Math.abs(value - widths[0]) < 0.05),
  );
  let field = $state<ReturnType<typeof NumberField>>();
  const preview = createEditPreview();

  function showWidth(value: number | null) {
    if (value === null) preview.clear();
    else preview.show(chain => chain.setColumnWidth(index, value));
  }

  const limits = $derived({ min: minWidthFor(count), max: MAX_WIDTH });
</script>

<div class="layout-panel">
  <div class="step-row">
    <button
      type="button"
      class="step"
      aria-label="Previous column"
      disabled={index <= 0}
      onmousedown={event => event.preventDefault()}
      onclick={() => {
        field?.settle();
        onStep(-1);
      }}>‹</button
    >
    <span class="where">Column {index + 1} of {count}</span>
    <button
      type="button"
      class="step"
      aria-label="Next column"
      disabled={index >= count - 1}
      onmousedown={event => event.preventDefault()}
      onclick={() => {
        field?.settle();
        onStep(1);
      }}>›</button
    >
  </div>
  <NumberField
    bind:this={field}
    label="Width"
    unit="%"
    value={widths[index] ?? 0}
    {limits}
    decimals={1}
    width={4}
    live={false}
    onPreview={showWidth}
    action="column-width"
    onChange={value => {
      if (value !== null) onWidth(index, value);
    }}
  />
  <div class="presets">
    <button
      type="button"
      class="preset"
      class:on={equal}
      onmousedown={event => event.preventDefault()}
      onclick={() => {
        field?.settle();
        onWidths(Array(count).fill(100 / count));
      }}>Equal</button
    >
    {#if count === 2}
      {#each TWO_COLUMN_PRESETS.slice(1) as preset, position (position)}
        <button
          type="button"
          class="preset"
          class:on={sameLayout(preset, widths)}
          onmousedown={event => event.preventDefault()}
          onclick={() => {
            field?.settle();
            onWidths(preset);
          }}>{TWO_LABELS[position + 1]}</button
        >
      {/each}
    {/if}
  </div>
</div>

<style>
  .layout-panel {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 15rem;
    padding: 4px 8px 6px;
  }

  .step-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .where {
    color: rgb(255 255 255 / 0.7);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .step {
    display: grid;
    place-items: center;
    width: var(--dock-button, 36px);
    height: var(--dock-button, 36px);
    border-radius: 9px;
    color: rgb(255 255 255 / 0.8);
    font-size: 1.25rem;
    -webkit-tap-highlight-color: transparent;
  }

  .step:disabled {
    opacity: 0.34;
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }

  .preset {
    min-height: var(--dock-button, 36px);
    padding: 0 12px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.7);
    font-size: 0.8125rem;
    -webkit-tap-highlight-color: transparent;
  }

  .preset.on {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }
</style>
