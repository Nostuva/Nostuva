<script lang="ts">
  import {
    highlightFill,
    HIGHLIGHT_PRESET_IDS,
    presetColours,
    TEXT_PRESET_IDS,
  } from "../extensions/textStyle/palette";
  import { normalizeHex } from "../extensions/textStyle/colorMath";
  import ColourPicker from "./ColourPicker.svelte";

  interface Props {
    kind: "text" | "highlight";
    current: string | null;
    swatches?: readonly { id: string; label: string; hex: string }[];
    clearLabel?: string | null;
    onPick: (hex: string) => void;
    onAdjust: (hex: string) => void;
    onBegin: () => void;
    onRevert: () => void;
    onClear: () => void;
    onClose: () => void;
  }

  let {
    kind,
    current,
    swatches,
    clearLabel: clearText,
    onPick,
    onAdjust,
    onBegin,
    onRevert,
    onClear,
    onClose,
  }: Props = $props();

  let picking = $state(false);
  let picker = $state<ReturnType<typeof ColourPicker>>();

  function startPicking() {
    onBegin();
    picking = true;
  }

  export function cancel() {
    if (!picking) return;
    picker?.discard();
    onRevert();
  }

  const presets = $derived(
    swatches ??
      presetColours(kind === "text" ? TEXT_PRESET_IDS : HIGHLIGHT_PRESET_IDS),
  );
  const currentHex = $derived(current ? normalizeHex(current) : null);
  const custom = $derived(
    currentHex !== null && !presets.some(preset => preset.hex === currentHex),
  );
  const clearLabel = $derived(
    clearText === undefined
      ? kind === "text"
        ? "Default colour"
        : "No highlight"
      : clearText,
  );
  const fill = (hex: string) =>
    kind === "highlight" && !swatches ? (highlightFill(hex) ?? hex) : hex;
</script>

{#if picking}
  <ColourPicker
    bind:this={picker}
    value={currentHex ?? presets[0]?.hex ?? "#7fd0f0"}
    {kind}
    onApply={onAdjust}
    onDone={onClose}
    onCancel={() => {
      cancel();
      onClose();
    }}
  />
{:else}
  <div
    class="cells"
    role="group"
    aria-label={kind === "text" ? "Text colour" : "Highlight"}
  >
    {#if clearLabel !== null}
      <button
        type="button"
        class="cell"
        class:on={currentHex === null}
        aria-label={clearLabel}
        title={clearLabel}
        data-colour-choice="clear"
        onmousedown={event => event.preventDefault()}
        onclick={() => {
          onClear();
          onClose();
        }}
      >
        <span class="chip none"></span>
      </button>
    {/if}
    {#each presets as preset (preset.id)}
      <button
        type="button"
        class="cell"
        class:on={currentHex === preset.hex}
        aria-label={preset.label}
        title={preset.label}
        data-colour-choice={preset.id}
        onmousedown={event => event.preventDefault()}
        onclick={() => {
          onPick(preset.hex);
          onClose();
        }}
      >
        <span class="chip" style:background={fill(preset.hex)}></span>
      </button>
    {/each}
    <button
      type="button"
      class="cell"
      class:on={custom}
      aria-label="Pick a colour"
      title="Pick a colour"
      data-colour-choice="picker"
      onmousedown={event => event.preventDefault()}
      onclick={startPicking}
    >
      <span
        class="chip wheel"
        style:background={custom && currentHex ? fill(currentHex) : undefined}
      ></span>
    </button>
  </div>
{/if}

<style>
  .cells {
    display: flex;
    gap: 2px;
  }

  .cell {
    display: grid;
    place-items: center;
    width: var(--dock-button, 36px);
    height: var(--dock-button, 36px);
    border-radius: 9px;
    -webkit-tap-highlight-color: transparent;
  }

  @media (hover: hover) {
    .cell:hover {
      background: rgb(255 255 255 / 0.08);
    }
  }

  .cell:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .cell.on {
    background: rgb(127 208 240 / 0.14);
  }

  .chip {
    display: block;
    width: 1.375rem;
    height: 1.375rem;
    border: 1px solid rgb(255 255 255 / 0.2);
    border-radius: 999px;
  }

  .cell.on .chip {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .chip.none {
    background: linear-gradient(
      135deg,
      transparent calc(50% - 1px),
      rgb(255 255 255 / 0.5) calc(50% - 1px) calc(50% + 1px),
      transparent calc(50% + 1px)
    );
  }

  .chip.wheel {
    background: conic-gradient(#f66, #fd6, #6f6, #6ff, #66f, #f6f, #f66);
  }
</style>
