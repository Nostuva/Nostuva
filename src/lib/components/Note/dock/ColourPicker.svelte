<script lang="ts">
  import { untrack } from "svelte";
  import {
    contrastRatio,
    hexToRgb,
    hsvToRgb,
    normalizeHex,
    rgbToHex,
    rgbToHsv,
    type Hsv,
  } from "../extensions/textStyle/colorMath";
  import { groundRgb, readCssToken } from "../extensions/textStyle/palette";

  interface Props {
    value: string;
    kind: "text" | "highlight";
    onApply: (hex: string) => void;
    onDone: () => void;
    onCancel: () => void;
  }

  const KEY_STEP = 0.02;
  const HUE_STEP = 4;
  const LOW_CONTRAST = 3;

  let { value, kind, onApply, onDone, onCancel }: Props = $props();

  let hsv = $state<Hsv>(
    untrack(() => rgbToHsv(hexToRgb(value) ?? [127, 208, 240])),
  );
  let hexDraft = $state<string | null>(null);
  let square = $state<HTMLElement>();
  let bar = $state<HTMLElement>();

  const hex = $derived(rgbToHex(hsvToRgb(hsv)));
  const hueColour = $derived(
    rgbToHex(hsvToRgb({ hue: hsv.hue, saturation: 1, value: 1 })),
  );
  const lowContrast = $derived.by(() => {
    if (kind !== "text") return false;
    const rgb = hexToRgb(hex);
    return !!rgb && contrastRatio(rgb, groundRgb(readCssToken)) < LOW_CONTRAST;
  });

  function unit(value: number): number {
    return Math.min(1, Math.max(0, value));
  }

  function dragOn(
    event: PointerEvent,
    area: HTMLElement | undefined,
    update: (x: number, y: number) => void,
  ) {
    if (!area) return;
    event.preventDefault();
    area.setPointerCapture(event.pointerId);
    function move(point: PointerEvent) {
      const box = area!.getBoundingClientRect();
      update(
        unit((point.clientX - box.left) / box.width),
        unit((point.clientY - box.top) / box.height),
      );
    }
    function end(point: PointerEvent) {
      area!.removeEventListener("pointermove", move);
      area!.removeEventListener("pointerup", end);
      area!.removeEventListener("pointercancel", end);
      if (area!.hasPointerCapture(point.pointerId)) {
        area!.releasePointerCapture(point.pointerId);
      }
      if (point.type === "pointerup") onApply(hex);
    }
    move(event);
    area.addEventListener("pointermove", move);
    area.addEventListener("pointerup", end);
    area.addEventListener("pointercancel", end);
  }

  function squareDown(event: PointerEvent) {
    dragOn(event, square, (x, y) => {
      hsv = { ...hsv, saturation: x, value: 1 - y };
      hexDraft = null;
    });
  }

  function barDown(event: PointerEvent) {
    dragOn(event, bar, x => {
      hsv = { ...hsv, hue: x * 360 };
      hexDraft = null;
    });
  }

  function squareKey(event: KeyboardEvent) {
    const move: Record<string, [number, number]> = {
      ArrowLeft: [-KEY_STEP, 0],
      ArrowRight: [KEY_STEP, 0],
      ArrowUp: [0, KEY_STEP],
      ArrowDown: [0, -KEY_STEP],
    };
    const delta = move[event.key];
    if (!delta) return;
    event.preventDefault();
    hsv = {
      ...hsv,
      saturation: unit(hsv.saturation + delta[0]),
      value: unit(hsv.value + delta[1]),
    };
    hexDraft = null;
    onApply(hex);
  }

  function barKey(event: KeyboardEvent) {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowUp"
        ? HUE_STEP
        : event.key === "ArrowLeft" || event.key === "ArrowDown"
          ? -HUE_STEP
          : 0;
    if (!step) return;
    event.preventDefault();
    hsv = { ...hsv, hue: (hsv.hue + step + 360) % 360 };
    hexDraft = null;
    onApply(hex);
  }

  function hexInput(event: Event) {
    hexDraft = (event.currentTarget as HTMLInputElement).value;
    const parsed = normalizeHex(hexDraft);
    const rgb = parsed ? hexToRgb(parsed) : null;
    if (rgb) hsv = rgbToHsv(rgb);
  }

  export function discard() {
    hexDraft = null;
  }

  function hexCommit() {
    if (hexDraft === null) return;
    const parsed = normalizeHex(hexDraft);
    hexDraft = null;
    if (parsed) onApply(parsed);
  }
</script>

<div class="picker" data-colour-picker>
  <div
    bind:this={square}
    class="square"
    role="slider"
    tabindex="0"
    aria-label="Saturation and brightness"
    aria-valuetext={hex}
    aria-valuenow={Math.round(hsv.saturation * 100)}
    style:--hue={hueColour}
    onpointerdown={squareDown}
    onkeydown={squareKey}
  >
    <span
      class="knob"
      style:left="{hsv.saturation * 100}%"
      style:top="{(1 - hsv.value) * 100}%"
      style:--chip={hex}
    ></span>
  </div>
  <div
    bind:this={bar}
    class="hue"
    role="slider"
    tabindex="0"
    aria-label="Hue"
    aria-valuemin="0"
    aria-valuemax="360"
    aria-valuenow={Math.round(hsv.hue)}
    onpointerdown={barDown}
    onkeydown={barKey}
  >
    <span
      class="knob"
      style:left="{(hsv.hue / 360) * 100}%"
      style:--chip={hueColour}
    ></span>
  </div>
  <div class="readout">
    <span class="preview" style:background={hex}></span>
    <label class="hex">
      <span class="hash" aria-hidden="true">#</span>
      <input
        type="text"
        inputmode="text"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        maxlength="7"
        aria-label="Hex colour"
        value={hexDraft ?? hex.slice(1).toUpperCase()}
        oninput={hexInput}
        onblur={hexCommit}
        onkeydown={event => {
          if (event.key !== "Enter") return;
          event.preventDefault();
          hexCommit();
        }}
      />
    </label>
  </div>
  {#if lowContrast}
    <p class="warn" role="status">Hard to read on the page</p>
  {/if}
  <div class="actions">
    <button
      type="button"
      class="cancel"
      data-picker-action="cancel"
      onmousedown={event => event.preventDefault()}
      onclick={onCancel}>Cancel</button
    >
    <button
      type="button"
      class="done"
      data-picker-action="done"
      onmousedown={event => event.preventDefault()}
      onclick={onDone}>Done</button
    >
  </div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(20rem, calc(100vw - 60px));
    padding: 7px;
  }

  .square,
  .hue {
    position: relative;
    touch-action: none;
    cursor: crosshair;
    outline: none;
  }

  .square {
    height: 9.5rem;
    border-radius: 8px;
    background:
      linear-gradient(to top, #000, transparent),
      linear-gradient(to right, #fff, var(--hue));
  }

  .hue {
    height: 1.5rem;
    border-radius: 999px;
    background: linear-gradient(
      90deg,
      #f00,
      #ff0,
      #0f0,
      #0ff,
      #00f,
      #f0f,
      #f00
    );
  }

  .square:focus-visible,
  .hue:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .knob {
    position: absolute;
    width: 1.5rem;
    height: 1.5rem;
    border: 3px solid #fff;
    border-radius: 999px;
    background: var(--chip);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .hue .knob {
    top: 50%;
  }

  .readout {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .preview {
    flex: none;
    width: var(--dock-button, 44px);
    height: var(--dock-button, 44px);
    border: 1px solid rgb(255 255 255 / 0.18);
    border-radius: 9px;
  }

  .hex {
    display: flex;
    flex: 1 1 auto;
    align-items: baseline;
    gap: 2px;
    min-width: 0;
    border-bottom: 1px solid rgb(255 255 255 / 0.28);
    padding: 8px 2px 6px;
  }

  .hex:focus-within {
    border-bottom-color: var(--nk-cyan);
  }

  .hash {
    color: rgb(255 255 255 / 0.5);
  }

  .hex input {
    width: 7ch;
    padding: 0;
    border: 0;
    background: transparent;
    color: rgb(255 255 255 / 0.92);
    font: inherit;
    font-size: 1.0625rem;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
    outline: none;
    user-select: text;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
    margin-top: -4px;
  }

  .done,
  .cancel {
    height: var(--dock-button, 44px);
    padding: 0 16px;
    border-radius: 9px;
    font-size: 0.875rem;
    -webkit-tap-highlight-color: transparent;
  }

  .done {
    color: var(--nk-cyan-soft);
  }

  .cancel {
    color: rgb(255 255 255 / 0.7);
  }

  .warn {
    margin: -4px 0 0;
    color: var(--nk-amber);
    font-size: 0.75rem;
  }
</style>
