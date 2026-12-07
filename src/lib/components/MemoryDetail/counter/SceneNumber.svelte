<script lang="ts">
  import { portalWithin } from "$lib/attachments";
  import { ROOM } from "$lib/scene/room/pack";
  import { boxInView, roomFraming } from "$lib/scene/room/framing";
  import { stageView } from "$lib/scene/stage.svelte";
  import { shadowAt } from "$lib/scene/room/interlude";
  import SceneFace from "./SceneFace.svelte";

  interface Props {
    value: number;
    label: string;
    formerLabel?: string | null;
    onactivate?: () => void;
    activateLabel?: string;
    blank?: boolean;
    portal?: boolean;
  }

  let {
    value,
    label,
    formerLabel = null,
    onactivate,
    activateLabel,
    blank = false,
    portal = true,
  }: Props = $props();

  const stage = stageView();

  let innerWidth = $state(
    typeof window === "undefined" ? 1080 : window.innerWidth,
  );
  let innerHeight = $state(
    typeof window === "undefined" ? 2400 : window.innerHeight,
  );

  const BLANK_FACE = "--";

  const box = $derived(
    stage.box ?? {
      left: 0,
      top: 0,
      width: innerWidth,
      height: innerHeight,
    },
  );
  const framing = $derived(
    stage.framing ?? roomFraming({ w: box.width, h: box.height }, ROOM.boxes),
  );
  function place(target: { x0: number; y0: number; x1: number; y1: number }) {
    const rect = boxInView(target, framing);
    return { ...rect, left: rect.left + box.left, top: rect.top + box.top };
  }
  const labelRect = $derived(place(ROOM.anchor.label));
  const numberRect = $derived(place(ROOM.anchor.number));
  const veil = $derived(stage.veil);
  const before = $derived(
    !!formerLabel &&
      (veil.stage === "pending" ||
        veil.stage === "breath" ||
        veil.stage === "darken"),
  );
  const text = $derived(
    before ? "0" : blank ? BLANK_FACE : String(Math.max(0, Math.round(value))),
  );
  const shownLabel = $derived(before ? formerLabel! : label);
  const letteringOpacity = $derived.by(() => {
    if (veil.stage === "black") return 0;
    if (veil.stage === "fade") return 1 - veil.cover;
    if (veil.stage !== "darken") return 1;
    const centre = {
      x: (numberRect.left + numberRect.width / 2 - box.left) / box.width,
      y: (numberRect.top + numberRect.height / 2 - box.top) / box.height,
    };
    return 1 - shadowAt(veil.darkness, centre.x, centre.y);
  });
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div
  class="scene-layer"
  {@attach portal ? portalWithin("[data-route-surface]") : undefined}
>
  <SceneFace
    label={labelRect}
    number={numberRect}
    {text}
    labelText={shownLabel}
    opacity={letteringOpacity}
    {onactivate}
    {activateLabel}
  />
</div>

<style>
  .scene-layer {
    display: contents;
  }
</style>
