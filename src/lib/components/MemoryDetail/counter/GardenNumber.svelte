<script lang="ts">
  import { depthProof } from "$lib/scene/garden/depth.svelte";
  import { STONE_DEPTH } from "$lib/scene/garden/renderer";
  import { portalWithin } from "$lib/attachments";
  import { GARDEN } from "$lib/scene/garden/pack";
  import { stoneDigitSize } from "$lib/scene/garden/garden";
  import { roomFraming } from "$lib/scene/room/framing";
  import { stageView } from "$lib/scene/stage.svelte";
  import { daysLabel } from "$lib/utils/counterLabel";

  interface Props {
    value: number;
    onactivate?: () => void;
    portal?: boolean;
  }

  let { value, onactivate, portal = true }: Props = $props();

  const stage = stageView();

  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);

  const box = $derived(
    stage.box ?? {
      left: 0,
      top: 0,
      width: innerWidth,
      height: innerHeight,
    },
  );
  const framing = $derived(
    stage.gardenFraming ??
      roomFraming({ w: box.width, h: box.height }, GARDEN.boxes),
  );
  const count = $derived(Math.max(0, Math.round(stage.heldCount ?? value)));
  const text = $derived(String(count));
  const labelText = $derived(daysLabel("since", count));
  const scale = $derived(framing.scale);

  const lean = $derived(
    depthProof.switches.tilt && depthProof.live
      ? depthProof.tilt.map(v => v * STONE_DEPTH)
      : [0, 0],
  );

  function at(x: number, y: number) {
    return {
      left: box.left + framing.offsetX + (x + lean[0]) * scale,
      top: box.top + framing.offsetY + (y + lean[1]) * scale,
    };
  }

  const number = $derived(at(GARDEN.number.x, GARDEN.number.top));
  const label = $derived(at(GARDEN.label.x, GARDEN.label.top));
  const numberSize = $derived(
    stoneDigitSize(text, GARDEN.number.size, GARDEN.number.max_width) * scale,
  );
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div
  class="garden-layer"
  style:--unit="{scale * GARDEN.inkPixel}px"
  {@attach portal ? portalWithin("[data-route-surface]") : undefined}
>
  <p
    class="stone label"
    aria-hidden="true"
    style:left="{label.left}px"
    style:top="{label.top}px"
    style:font-size="{GARDEN.label.size * scale}px"
  >
    {labelText}
  </p>
  <div
    class="stone number"
    style:left="{number.left}px"
    style:top="{number.top}px"
    style:font-size="{numberSize}px"
  >
    {#if onactivate}
      <button
        type="button"
        class="face"
        aria-label="{labelText} {text}. Back to today"
        onclick={onactivate}>{text}</button
      >
    {:else}
      <p class="face" aria-label="{labelText} {text}">{text}</p>
    {/if}
  </div>
</div>

<style>
  .garden-layer {
    display: contents;
  }

  .stone {
    position: fixed;
    z-index: 1;
    margin: 0;
    transform: translateX(-50%);
    pointer-events: none;
    white-space: nowrap;
    color: rgb(47 42 36 / 0.88);
    mix-blend-mode: multiply;
    text-shadow:
      calc(-1 * var(--unit)) calc(-1 * var(--unit)) 0 rgb(0 0 0 / 0.35),
      var(--unit) calc(2 * var(--unit)) 0 rgb(255 255 255 / 0.22);
  }

  .label {
    font-family: var(--font-sans, system-ui, sans-serif);
    line-height: 1;
    letter-spacing: 0.3em;
    text-indent: 0.3em;
    text-transform: uppercase;
  }

  .number {
    font-family: "Spectral", Georgia, serif;
    font-weight: 400;
    line-height: 1;
  }

  .face {
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    line-height: 0.82;
    font-variant-numeric: lining-nums tabular-nums;
    -webkit-tap-highlight-color: transparent;
  }

  button.face {
    pointer-events: auto;
    cursor: pointer;
  }

  button.face:focus-visible {
    outline: 1px solid rgb(47 42 36 / 0.6);
    outline-offset: 0.3rem;
  }
</style>
