<script lang="ts">
  import NumberField from "$lib/components/Note/NumberField.svelte";
  import { STYLE_LIMITS, type StyleOf } from "$lib/pdf/styleModel";

  const axes = ["headWidth", "headHeight"] as const;
  let {
    shape,
    onChange,
    onCommit,
  }: {
    shape: StyleOf["stroke"];
    onChange: (patch: Partial<StyleOf["stroke"]>, final?: boolean) => void;
    onCommit?: () => void;
  } = $props();
</script>

<div class="dimensions" role="group" aria-label="Arrowhead dimensions">
  {#each axes as axis (axis)}
    <NumberField
      label={axis === "headWidth" ? "Head width" : "Head height"}
      unit="×"
      value={shape[axis]}
      limits={STYLE_LIMITS.arrowHead}
      decimals={1}
      step={0.5}
      width={3}
      action={axis === "headWidth"
        ? "pdf-arrow-head-width"
        : "pdf-arrow-head-height"}
      onChange={value => value !== null && onChange({ [axis]: value }, false)}
      onFinish={onCommit}
    >
      {#snippet caption()}
        {axis === "headWidth" ? "Head width" : "Head height"}
      {/snippet}
    </NumberField>
  {/each}
</div>

<style>
  .dimensions {
    display: flex;
    align-items: center;
    gap: 4px;
    padding-inline: 2px;
  }

  .dimensions :global(.number-field) {
    --value-size: 1rem;
    position: relative;
    width: 72px;
  }

  .dimensions :global(.entry) {
    box-sizing: border-box;
    height: var(--panel-control, 44px);
    align-items: baseline;
    justify-content: center;
    margin: 0;
    padding: 14px 0 0;
  }

  .dimensions :global(.unit) {
    align-self: baseline;
  }

  .dimensions :global(.caption) {
    position: absolute;
    inset: 1px 0 auto;
    padding: 0;
    text-align: center;
    pointer-events: none;
    white-space: nowrap;

    font-size: 0.6875rem;
  }
</style>
