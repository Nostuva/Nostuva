<script lang="ts">
  import type { Snippet } from "svelte";
  import type { CounterMeta } from "$lib/types/counters";
  import type { CounterDockActions } from "$lib/types";
  import GardenNumber from "./GardenNumber.svelte";
  import SceneNumber from "./SceneNumber.svelte";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import { stageView } from "$lib/scene/stage.svelte";
  import CounterDock from "./CounterDock.svelte";
  import { dockDateLine } from "./floorLine";
  import { daysLabel } from "$lib/utils/counterLabel";
  import { timelineUnit } from "./timeline";
  import { computeCounterValue } from "$lib/db/counters";
  import { countdownOriginLine } from "$lib/utils/counterOrigin";

  interface Props {
    memoryTitle?: string | null;
    counterMeta: CounterMeta;
    titleField?: Snippet;
    portal?: boolean;
    line?: boolean;
    note?: string | null;
    onnote?: (note: string | null) => void;
    registerFlush?: (flush: () => void) => () => void;
    dock?: CounterDockActions;
  }

  let {
    memoryTitle,
    counterMeta,
    titleField,
    portal = true,
    line = true,
    note = null,
    onnote,
    registerFlush,
    dock,
  }: Props = $props();

  const stage = stageView();

  let timeline = $state<ReturnType<typeof CounterDock> | null>(null);

  const today = liveToday(() => counterMeta.timezone);
  const value = $derived(computeCounterValue(counterMeta, today.value));
  const wasCountdown = $derived(counterMeta.origin_kind === "decrease");
  const stripAway = $derived(stage.phase === "arrival");
  const originLine = $derived(countdownOriginLine(counterMeta));
</script>

<div class="counter-view flex min-h-0 w-full flex-1 flex-col">
  {#if wasCountdown}
    <SceneNumber
      {value}
      label={daysLabel("since", value)}
      formerLabel={daysLabel("until", 0)}
      {portal}
      onactivate={() => timeline?.recenter()}
      activateLabel="Back to today"
    />
    <div class="pointer-events-none flex-1"></div>
  {:else}
    <GardenNumber {value} {portal} onactivate={() => timeline?.recenter()} />
    <div class="pointer-events-none flex-1"></div>
  {/if}

  <CounterDock
    bind:this={timeline}
    title={memoryTitle}
    {titleField}
    {line}
    dateLine={dockDateLine({
      since: true,
      startDate: counterMeta.start_date,
      targetDate: today.value,
      originLine,
    })}
    unit={timelineUnit(value)}
    startDate={counterMeta.start_date}
    targetDate={today.value}
    {note}
    {onnote}
    {registerFlush}
    today={today.value}
    since
    away={stripAway}
    {...dock}
  />
</div>
