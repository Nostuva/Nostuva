<script lang="ts">
  import ToolButton from "./ToolButton.svelte";
  import ArrowHeadFields from "./ArrowHeadFields.svelte";
  import NumberField from "$lib/components/Note/NumberField.svelte";
  import PdfColourField from "../PdfColourField.svelte";
  import ColourSwatch from "../ColourSwatch.svelte";
  import {
    COLOUR_PRESETS,
    HIGHLIGHT_PRESETS,
    STYLE_LIMITS,
    opacityLimits,
    type StyleOf,
    type StyleTool,
  } from "$lib/pdf/styleModel";
  import type { ColourSlot } from "$lib/pdf/chromeLayers.svelte";

  type Patch = Partial<
    StyleOf["text"] & StyleOf["pen"] & StyleOf["highlight"] & StyleOf["box"]
  >;

  let {
    kind,
    style,
    disabled = false,
    inline = false,
    head = false,
    headOpen,
    onHead,
    onChange,
    onCommit,
    onColour,
  }: {
    kind: StyleTool;
    style: StyleOf[StyleTool];
    disabled?: boolean;
    inline?: boolean;
    head?: boolean;
    headOpen?: boolean;
    onHead?: () => void;
    onChange: (patch: Patch, final?: boolean) => void;
    onCommit?: () => void;
    onColour?: (slot: ColourSlot) => void;
  } = $props();

  const text = $derived(style as StyleOf["text"]);
  const pen = $derived(style as StyleOf["pen"]);
  const mark = $derived(style as StyleOf["highlight"]);
  const shape = $derived(style as StyleOf["box"]);
  const percent = (opacity: number) => Math.round(opacity * 100);
  const percentLimits = $derived({
    min: Math.round(opacityLimits(kind).min * 100),
    max: 100,
  });
</script>

{#snippet colourControl(
  slot: ColourSlot,
  label: string,
  value: string | null,
  swatches: readonly { id: string; label: string; hex: string }[],
  clear: string | null,
  apply: (colour: string | null, final: boolean) => void,
)}
  {#if inline}
    <PdfColourField
      {label}
      {value}
      {swatches}
      clearLabel={clear}
      compact
      ring={slot === "outline"}
      {disabled}
      onChange={colour => apply(colour, false)}
      onClear={() => apply(null, true)}
      onFinish={onCommit}
    />
  {:else}
    <button
      type="button"
      class="swatch-button"
      aria-label={label === "Colour" ? "Colour" : `${label} colour`}
      title={label}
      {disabled}
      onclick={() => onColour?.(slot)}
    >
      <ColourSwatch {value} ring={slot === "outline"} />
    </button>
  {/if}
{/snippet}

<div class="fields" class:inline data-pdf-style={kind}>
  {#if kind === "text"}
    {@render colourControl(
      "colour",
      "Colour",
      text.color,
      COLOUR_PRESETS,
      null,
      (colour, final) => colour && onChange({ color: colour }, final),
    )}
    <NumberField
      compact
      label="Size"
      unit="pt"
      value={text.size}
      limits={STYLE_LIMITS.textSize}
      width={3}
      action="pdf-text-size"
      onChange={size => size !== null && onChange({ size }, false)}
      onFinish={onCommit}
    />
  {:else if kind === "pen"}
    {@render colourControl(
      "colour",
      "Colour",
      pen.color,
      COLOUR_PRESETS,
      null,
      (colour, final) => colour && onChange({ color: colour }, final),
    )}
    <NumberField
      compact
      label="Thickness"
      unit="pt"
      value={pen.thickness}
      limits={STYLE_LIMITS.penThickness}
      decimals={1}
      width={4}
      action="pdf-pen-thickness"
      onChange={thickness =>
        thickness !== null && onChange({ thickness }, false)}
      onFinish={onCommit}
    />
    <NumberField
      compact
      label="Opacity"
      unit="%"
      value={percent(pen.opacity)}
      limits={percentLimits}
      width={3}
      action="pdf-pen-opacity"
      onChange={value =>
        value !== null && onChange({ opacity: value / 100 }, false)}
      onFinish={onCommit}
    />
  {:else if kind === "highlight"}
    {@render colourControl(
      "colour",
      "Colour",
      mark.color,
      HIGHLIGHT_PRESETS,
      null,
      (colour, final) => colour && onChange({ color: colour }, final),
    )}
  {:else}
    {@render colourControl(
      "outline",
      kind === "box" ? "Outline" : "Colour",
      shape.stroke,
      COLOUR_PRESETS,
      null,
      (colour, final) => colour && onChange({ stroke: colour }, final),
    )}
    {#if kind === "box"}
      {@render colourControl(
        "fill",
        "Fill",
        shape.fill,
        COLOUR_PRESETS,
        "No fill",
        (colour, final) => onChange({ fill: colour }, final),
      )}
    {/if}
    <NumberField
      compact
      label="Thickness"
      unit="pt"
      value={shape.width}
      limits={STYLE_LIMITS.shapeWidth}
      decimals={1}
      width={4}
      action="pdf-shape-thickness"
      onChange={width => width !== null && onChange({ width }, false)}
      onFinish={onCommit}
    />
    {#if head}
      {#if onHead}
        <ToolButton
          text="Head"
          label="Arrowhead dimensions"
          anchor="head"
          expanded={headOpen}
          {disabled}
          onclick={onHead}
        />
      {:else}
        <ArrowHeadFields {shape} {onChange} {onCommit} />
      {/if}
    {/if}
    <NumberField
      compact
      label="Opacity"
      unit="%"
      value={percent(shape.opacity)}
      limits={percentLimits}
      width={3}
      action="pdf-shape-opacity"
      onChange={value =>
        value !== null && onChange({ opacity: value / 100 }, false)}
      onFinish={onCommit}
    />
  {/if}
</div>

<style>
  .fields {
    --panel-control: 44px;
    display: flex;
    align-items: center;
    flex: none;
  }

  .fields.inline {
    --panel-control: 36px;
    gap: 4px;
  }

  .fields :global(.number-field) {
    flex: none;
  }

  .fields:not(.inline) :global(.number-field) {
    min-width: 44px;
  }

  .fields :global(.number-field + .number-field) {
    margin-inline-start: 12px;
  }

  .fields :global(.entry) {
    border-bottom-color: rgb(255 255 255 / 0.22);
  }

  .swatch-button {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 9999px;
    -webkit-tap-highlight-color: transparent;
  }

  .swatch-button:active:not(:disabled) {
    background: rgb(255 255 255 / 0.1);
  }

  .swatch-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .swatch-button:disabled {
    opacity: 0.35;
  }
</style>
