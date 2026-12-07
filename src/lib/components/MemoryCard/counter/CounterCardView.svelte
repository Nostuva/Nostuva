<script lang="ts">
  import { computeCounterValue, computeStreaks } from "$lib/db/counters";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import type { CardVariant } from "$lib/utils/memoryLayout";
  import CounterMemory from "../../cards/CounterMemory.svelte";
  import { activityDays, formatDay } from "./format";
  import { counterFace } from "./face";

  interface Props {
    title: string;
    meta: CounterMeta;
    entries: CounterEntry[];
    today: string;
    height?: number;
    variant?: CardVariant;
  }

  const HISTORY_WEEKS = 30;

  let {
    title,
    meta,
    entries,
    today,
    height,
    variant = "compact",
  }: Props = $props();

  const value = $derived(computeCounterValue(meta, today));
  const face = $derived(counterFace(meta, value, today));
  const origin = $derived(
    meta.origin_kind === "decrease" &&
      meta.origin_start_date &&
      meta.origin_target_date
      ? { from: meta.origin_start_date, to: meta.origin_target_date }
      : null,
  );
  const streaks = $derived(computeStreaks(entries, today));
  const history = $derived(
    activityDays(
      new Set(
        entries
          .filter(entry => entry.increment_count > 0)
          .map(entry => entry.entry_date),
      ),
      today,
      HISTORY_WEEKS * 7,
    ),
  );
</script>

{#if meta.kind === "decrease"}
  <CounterMemory
    kind="countdown"
    {variant}
    mode={face.mode === "since" ? undefined : face.mode}
    value={face.value}
    label={face.label}
    {title}
    {today}
    {height}
    target={meta.target_date ?? undefined}
  />
{:else if meta.kind === "increase_auto"}
  <CounterMemory
    kind="countup"
    {variant}
    value={face.value}
    label={face.label}
    {title}
    {today}
    {height}
    since={meta.start_date}
    {origin}
  />
{:else}
  <CounterMemory
    kind="manual"
    {variant}
    value={String(value)}
    {title}
    {today}
    {height}
    {history}
    meta="Since {formatDay(meta.start_date)}"
    streak={streaks.current_streak}
    best={streaks.best_streak}
  />
{/if}
