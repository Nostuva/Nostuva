<script lang="ts">
  import { untrack } from "svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import MonthCalendar, {
    type DayMark,
  } from "$lib/components/MonthCalendar.svelte";
  import { localDateString } from "$lib/db/counters";
  import { memoryStore } from "$lib/memoryStore";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import { resolveGlowColor, resolveTextColor } from "$lib/utils/counterColors";
  import CounterDayPanel from "./CounterDayPanel.svelte";

  interface Props {
    open: boolean;
    memoryId: string;
    counterMeta: CounterMeta;
    counterEntries: CounterEntry[];
    initialDate?: string | null;
    onClose: () => void;
  }

  let {
    open,
    memoryId,
    counterMeta,
    counterEntries,
    initialDate = null,
    onClose,
  }: Props = $props();

  let selectedDate = $state<string | null>(null);
  let pendingByDate = $state<Record<string, number>>({});
  let writeQueue: Promise<void> = Promise.resolve();
  let wasOpen = false;

  const todayIso = $derived(localDateString(new Date(), counterMeta.timezone));
  const textColor = $derived(
    resolveTextColor(counterMeta.text_color, counterMeta.kind),
  );
  const glowColor = $derived(
    resolveGlowColor(counterMeta.glow_color, counterMeta.kind),
  );
  const entriesByDate = $derived(
    new Map(counterEntries.map(entry => [entry.entry_date, entry])),
  );
  const selectedEntry = $derived(
    selectedDate ? (entriesByDate.get(selectedDate) ?? null) : null,
  );

  $effect(() => {
    const isOpen = open;
    untrack(() => {
      if (isOpen && !wasOpen) selectedDate = initialDate;
      wasOpen = isOpen;
    });
  });

  function tapsOn(iso: string): number {
    const stored = entriesByDate.get(iso)?.increment_count ?? 0;
    return Math.max(0, stored + (pendingByDate[iso] ?? 0));
  }

  function markFor(iso: string): DayMark {
    return {
      count: tapsOn(iso),
      hasNote: !!entriesByDate.get(iso)?.note,
    };
  }

  const store = memoryStore();

  function handleAdjust(date: string, delta: number) {
    pendingByDate[date] = (pendingByDate[date] ?? 0) + delta;
    writeQueue = writeQueue.then(async () => {
      try {
        await store.counters.adjustDay(memoryId, date, delta);
        await store.refresh(memoryId);
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        logError(`Counter day adjustment failed: ${message}`);
      } finally {
        pendingByDate[date] = (pendingByDate[date] ?? 0) - delta;
      }
    });
  }
</script>

{#snippet dayPanel()}
  {#if selectedDate}
    <CounterDayPanel
      {memoryId}
      date={selectedDate}
      {todayIso}
      taps={tapsOn(selectedDate)}
      note={selectedEntry?.note ?? null}
      {textColor}
      {glowColor}
      onAdjust={handleAdjust}
    />
  {/if}
{/snippet}

<BottomSheet title="Calendar" {open} {onClose} variant="archive">
  <div class="cal-sheet" style="--text: {textColor}; --glow: {glowColor};">
    <MonthCalendar
      active={open}
      value={selectedDate}
      anchor={initialDate ?? todayIso}
      min={counterMeta.start_date}
      max={todayIso}
      {todayIso}
      marks={markFor}
      tint={glowColor}
      footer={selectedDate ? dayPanel : undefined}
      onSelect={iso => (selectedDate = iso)}
    />
  </div>
</BottomSheet>

<style>
  .cal-sheet {
    max-width: 30rem;
    margin: 0 auto;
    padding: 0.25rem 1.1rem max(1.25rem, var(--app-safe-area-bottom));
  }
</style>
