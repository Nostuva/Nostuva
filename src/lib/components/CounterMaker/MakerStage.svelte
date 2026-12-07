<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade } from "svelte/transition";
  import LotusPond from "$animations/LotusPond.svelte";
  import PlainBackground from "$lib/components/MemoryDetail/backgrounds/PlainBackground.svelte";
  import HostedStage from "$lib/components/MemoryDetail/backgrounds/HostedStage.svelte";
  import GardenStage from "$lib/components/MemoryDetail/backgrounds/GardenStage.svelte";
  import CounterAutomaticIncreaseView from "$lib/components/MemoryDetail/counter/CounterAutomaticIncreaseView.svelte";
  import CounterDecreaseView from "$lib/components/MemoryDetail/counter/CounterDecreaseView.svelte";
  import CounterManualIncreaseView from "$lib/components/MemoryDetail/counter/CounterManualIncreaseView.svelte";
  import { motion } from "$lib/motion/prefs.svelte";
  import type { CounterKind, CounterMeta } from "$lib/types/counters";
  import type { Size } from "$lib/scene/types";
  import type { SceneInsets } from "$lib/scene/sceneHost.svelte";
  import { resolveGlowColor } from "$lib/utils/counterColors";
  import TitleField from "./TitleField.svelte";
  import { titleHint } from "./model";

  interface Props {
    meta: CounterMeta;
    title: string;
    onsubmit: () => void;
    onescape: () => void;
    strip: boolean;
    pageSize: Size;
    framed: boolean;
    handoff: string | null;
    insets: SceneInsets;
  }

  const STAGE_IDENTITY = "counter-maker";

  const KIND_FADE_MS = 260;
  const COVERED_AFTER_MS = KIND_FADE_MS + 140;
  const WARM_AFTER_MS = 1400;
  const WARM_STEP_MS = 800;
  const WARM_FOR_MS = 450;
  const WARM_KINDS: CounterKind[] = ["increase_auto", "increase_manual"];

  let {
    meta,
    title = $bindable(),
    onsubmit,
    onescape,
    strip,
    pageSize,
    framed,
    handoff,
    insets,
  }: Props = $props();

  let warming = $state<CounterKind | null>(null);
  let covered = $state(false);

  $effect(() => {
    if (meta.kind === "decrease") {
      covered = false;
      return;
    }
    const settle = setTimeout(() => (covered = true), COVERED_AFTER_MS);
    return () => clearTimeout(settle);
  });

  $effect(() => {
    if (motion.reduced) return;
    const timers = WARM_KINDS.flatMap((kind, index) => {
      const begin = WARM_AFTER_MS + index * WARM_STEP_MS;
      return [
        setTimeout(() => (warming = kind), begin),
        setTimeout(() => (warming = null), begin + WARM_FOR_MS),
      ];
    });
    return () => timers.forEach(clearTimeout);
  });
</script>

{#snippet titleField()}
  <TitleField
    bind:value={title}
    placeholder={titleHint(meta.kind)}
    {onsubmit}
    {onescape}
  />
{/snippet}

{#snippet backdrop(
  shown: CounterMeta,
  field: Snippet | undefined,
  hosted: boolean,
)}
  {#if shown.kind === "decrease"}
    <div class="content">
      <CounterDecreaseView
        counterMeta={shown}
        titleField={field}
        line={strip}
        portal={false}
      />
    </div>
  {:else if shown.kind === "increase_auto"}
    {#if hosted}
      <HostedStage
        kind="garden"
        identity={STAGE_IDENTITY}
        {handoff}
        {insets}
        fadeMs={motion.reduced ? 0 : KIND_FADE_MS}
        props={{ waitingOnly: true, pageSize, framed }}
      />
    {:else}
      <GardenStage waitingOnly {pageSize} {framed} />
    {/if}
    <div class="content">
      <CounterAutomaticIncreaseView
        portal={hosted}
        counterMeta={shown}
        titleField={field}
        line={strip}
      />
    </div>
  {:else}
    <LotusPond glowColor={resolveGlowColor(shown.glow_color)} />
    <div class="content">
      <CounterManualIncreaseView
        draft
        memoryId={shown.memory_id}
        counterMeta={shown}
        counterEntries={[]}
        titleField={field}
      />
    </div>
  {/if}
{/snippet}

<HostedStage
  kind="room"
  identity={STAGE_IDENTITY}
  {handoff}
  {insets}
  props={{ waitingOnly: true, paused: covered, pageSize, framed }}
/>

{#key meta.kind}
  <div
    class="layer"
    data-stage-kind={meta.kind}
    transition:fade={{ duration: motion.reduced ? 0 : KIND_FADE_MS }}
  >
    {@render backdrop(meta, titleField, true)}
  </div>
{/key}

{#if warming && warming !== meta.kind}
  {@const kind = warming}
  <div class="layer warm" aria-hidden="true" inert>
    {@render backdrop({ ...meta, kind, scene: null }, undefined, false)}
  </div>
{/if}

<style>
  .content {
    position: relative;
    z-index: 1;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .warm {
    opacity: 0.01;
    pointer-events: none;
  }

  .layer {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: var(--stage-pad-top, 0px) var(--stage-pad-inline, 1rem)
      var(--stage-pad-bottom, 0px);
  }
</style>
