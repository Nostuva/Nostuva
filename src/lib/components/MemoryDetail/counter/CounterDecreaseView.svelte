<script lang="ts">
  import type { Snippet } from "svelte";
  import type { CounterMeta } from "$lib/types/counters";
  import type { CounterDockActions } from "$lib/types";
  import { computeCounterValue } from "$lib/db/counters";
  import SceneNumber from "./SceneNumber.svelte";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import { stageView } from "$lib/scene/stage.svelte";
  import CounterDock from "./CounterDock.svelte";
  import { dockDateLine } from "./floorLine";
  import { daysLabel } from "$lib/utils/counterLabel";
  import { timelineUnit } from "./timeline";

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
  const unit = $derived(timelineUnit(value));
  const undated = $derived(!counterMeta.target_date);
  const stripAway = $derived(stage.phase === "arrival");
</script>

<div class="counter-view flex min-h-0 w-full flex-1 flex-col">
  <SceneNumber
    {value}
    label={daysLabel("until", undated ? 0 : value)}
    blank={undated}
    {portal}
    onactivate={counterMeta.target_date
      ? () => timeline?.recenter()
      : undefined}
    activateLabel="Back to today"
  />

  <div class="pointer-events-none flex-1"></div>

  <CounterDock
    bind:this={timeline}
    title={memoryTitle}
    {titleField}
    {line}
    dateLine={dockDateLine({
      since: false,
      startDate: counterMeta.start_date,
      targetDate: counterMeta.target_date,
    })}
    {unit}
    startDate={counterMeta.start_date}
    targetDate={counterMeta.target_date}
    {note}
    {onnote}
    {registerFlush}
    today={today.value}
    away={stripAway}
    {...dock}
  />
</div>
