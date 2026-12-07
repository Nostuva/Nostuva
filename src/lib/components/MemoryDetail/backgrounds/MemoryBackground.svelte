<script lang="ts">
  import type { Memory } from "$lib/types/memories";
  import type { CounterMeta } from "$lib/types/counters";
  import type { AnimationBackground } from "$animations";
  import type { createKineticSumiController } from "$animations/kineticSumiState.svelte";
  import LotusPond from "$animations/LotusPond.svelte";
  import PlainBackground from "./PlainBackground.svelte";
  import NoteScene from "./NoteScene.svelte";
  import { noteChrome } from "$lib/components/Note/noteChrome.svelte";
  import { noteScenePrefs } from "$lib/runes/noteScenePrefs.svelte";

  interface Props {
    memory: Memory;
    counterMeta?: CounterMeta | null;
    override?: AnimationBackground | null;
    kineticSumi?: ReturnType<typeof createKineticSumiController>;
    kineticSumiComponent?: Promise<
      typeof import("$animations/KineticSumi.svelte")
    > | null;
  }

  let {
    memory,
    counterMeta = null,
    override = null,
    kineticSumi,
    kineticSumiComponent = null,
  }: Props = $props();

  import { resolveGlowColor } from "$lib/utils/counterColors";
  import { computeCounterValue } from "$lib/db/counters";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import { interludeSeen } from "$lib/scene/room/seen";
  import { memoryStore } from "$lib/memoryStore";
  import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
  import { motion as motionPrefs } from "$lib/motion/prefs.svelte";
  import RoomCurtain from "./RoomCurtain.svelte";
  import HostedStage from "./HostedStage.svelte";
  import { warn } from "@tauri-apps/plugin-log";

  function handleKineticSumiError(error: unknown) {
    const details = error instanceof Error ? error.message : String(error);
    console.warn(`Kinetic Sumi background failed to load: ${details}`);
  }

  const store = memoryStore();
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  const today = liveToday(() => counterMeta?.timezone ?? null);
  const countdownValue = $derived(
    counterMeta ? computeCounterValue(counterMeta, today.value) : 0,
  );

  const converted = $derived(
    counterMeta?.kind === "increase_auto" &&
      counterMeta?.origin_kind === "decrease",
  );
  const startsBlack = $derived(
    converted &&
      sceneSettings.enabled &&
      sceneSettings.motion !== "still" &&
      !motionPrefs.reduced &&
      !interludeSeen(
        store.seenStore(),
        memory.id,
        counterMeta?.origin_target_date ?? null,
      ),
  );

  const dayOver = $derived(
    counterMeta?.kind === "decrease" &&
      !!counterMeta.continue_as_since &&
      !!counterMeta.target_date &&
      today.value > counterMeta.target_date,
  );

  $effect(() => {
    if (!dayOver) return;
    store.counters
      .convertDue(memory.id)
      .catch(error =>
        warn(`Countdown conversion request failed: ${String(error)}`),
      );
  });

  const bg = $derived.by(() => {
    if (memory.type === "note") return "note";
    if (memory.type === "counter" && counterMeta) {
      if (counterMeta.kind === "increase_manual") return "pond";
      if (counterMeta.kind === "decrease") return "scene";
      if (counterMeta.origin_kind === "decrease") return "scene";
      return "garden";
    }
    return "plain";
  });
</script>

<svelte:window bind:innerWidth bind:innerHeight />

{#if memory.type === "note"}
  {#if noteScenePrefs.enabled}
    <NoteScene editor={noteChrome.editor} />
  {:else}
    <PlainBackground />
  {/if}
  {#if import.meta.env.DEV && override === "fog"}
    {#await import("$animations/FogEffect.svelte") then { default: FogEffect }}
      <FogEffect />
    {/await}
  {:else if import.meta.env.DEV && override === "kinetic-sumi"}
    <div class="kinetic-host" aria-hidden="true">
      <svelte:boundary onerror={handleKineticSumiError}>
        <div class="kinetic-loading" aria-hidden="true"></div>
        {#if kineticSumiComponent !== null && kineticSumi}
          {#await kineticSumiComponent then { default: KineticSumiBackground }}
            <KineticSumiBackground
              controller={kineticSumi}
              presentation="background"
            />
          {/await}
        {/if}
        {#snippet failed()}{/snippet}
      </svelte:boundary>
    </div>
  {/if}
{:else if bg === "pond"}
  <LotusPond glowColor={resolveGlowColor(counterMeta?.glow_color)} />
{:else if bg === "scene"}
  <RoomCurtain initial={startsBlack} />
  <HostedStage
    kind="room"
    identity={memory.id}
    props={{
      memoryId: memory.id,
      targetDate: counterMeta?.target_date ?? null,
      count: countdownValue,
      undated: !counterMeta?.target_date,
      converted,
      originDate: counterMeta?.origin_target_date ?? null,
      pageSize: { w: innerWidth, h: innerHeight },
      framed: true,
    }}
  />
{:else if bg === "garden"}
  <RoomCurtain initial={false} />
  <HostedStage
    kind="garden"
    identity={memory.id}
    props={{
      memoryId: memory.id,
      startDate: counterMeta?.start_date ?? null,
      count: countdownValue,
      today: today.value,
      pageSize: { w: innerWidth, h: innerHeight },
      framed: true,
    }}
  />
{:else}
  <PlainBackground />
{/if}

<style>
  .kinetic-host {
    position: fixed;
    inset: 0;
    z-index: 0;
    pointer-events: none;
  }

  .kinetic-loading {
    position: fixed;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    background:
      radial-gradient(
        ellipse 72% 58% at 50% 42%,
        rgba(167, 166, 161, 0.16),
        rgba(39, 37, 31, 0.1) 42%,
        transparent 72%
      ),
      radial-gradient(
        ellipse 120% 92% at 50% 48%,
        transparent 48%,
        rgba(0, 0, 0, 0.34) 100%
      ),
      #100f0c;
  }
</style>
