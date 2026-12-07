<script lang="ts">
  import {
    CUSTOM_SIZE_PX,
    customSizeValue,
  } from "../extensions/textStyle/sizes";
  import { createEditPreview } from "./editPreview";
  import NumberField from "../NumberField.svelte";

  interface Props {
    px: number;
    custom: boolean;
    onApply: (px: number) => void;
    onReset: () => void;
    onClose: () => void;
  }

  let { px, custom, onApply, onReset, onClose }: Props = $props();

  let field = $state<ReturnType<typeof NumberField>>();
  const preview = createEditPreview();

  function showSize(value: number | null) {
    const size = value === null ? null : customSizeValue(value);
    if (size) preview.show(chain => chain.setFontSize(size));
    else preview.clear();
  }
</script>

<div class="size-panel">
  <NumberField
    bind:this={field}
    label="Size"
    unit="px"
    value={px}
    limits={CUSTOM_SIZE_PX}
    decimals={0}
    width={3}
    live={false}
    onPreview={showSize}
    action="size-field"
    onEnter={onClose}
    onChange={value => {
      if (value !== null) onApply(value);
    }}
  />
  <button
    type="button"
    class="reset"
    disabled={!custom}
    onmousedown={event => event.preventDefault()}
    onclick={() => {
      field?.settle();
      onReset();
      onClose();
    }}>Default</button
  >
</div>

<style>
  .size-panel {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding: 2px 4px 2px 8px;
  }

  .reset {
    min-height: var(--dock-button, 36px);
    padding: 0 10px;
    border-radius: 9px;
    color: var(--nk-cyan-soft);
    font-size: 0.8125rem;
    -webkit-tap-highlight-color: transparent;
  }

  .reset:disabled {
    opacity: 0.34;
  }
</style>
