<script lang="ts">
  import { untrack } from "svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import {
    getCounterEntries,
    getCounterMeta,
    localDateString,
  } from "$lib/db/counters";
  import { takeCounterSnapshot } from "$lib/utils/counterSnapshots";
  import type { CardProps } from "./registry";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import CounterCardView from "./counter/CounterCardView.svelte";
  import MemoryShell from "../cards/MemoryShell.svelte";

  const HEIGHTS = { compact: 132, standard: 168 };

  let { memory, variant = "compact" }: CardProps = $props();

  const remembered = untrack(() => takeCounterSnapshot(memory.id));

  let meta = $state<CounterMeta | null>(remembered?.meta ?? null);
  let entries = $state<CounterEntry[]>(remembered?.entries ?? []);
  let failed = $state(false);

  const shownMeta = $derived(memory.counter?.meta ?? meta);
  const shownEntries = $derived(memory.counter?.entries ?? entries);
  const height = $derived(HEIGHTS[variant]);
  const title = $derived(memory.title?.trim() || "Counter");
  const today = $derived(localDateString(new Date(), shownMeta?.timezone));

  $effect(() => {
    if (memory.counter) return;
    const memoryId = memory.id;
    let cancelled = false;

    async function load() {
      try {
        const loadedMeta = await getCounterMeta(memoryId);
        const loadedEntries =
          loadedMeta?.kind === "increase_manual"
            ? await getCounterEntries(memoryId)
            : [];
        if (cancelled) return;
        meta = loadedMeta;
        entries = loadedEntries;
        failed = loadedMeta === null;
      } catch (e) {
        if (cancelled) return;
        failed = true;
        const message = e instanceof Error ? e.message : String(e);
        logError(`Counter card failed to load ${memoryId}: ${message}`);
      }
    }

    void load();
    return () => {
      cancelled = true;
    };
  });
</script>

{#if shownMeta}
  <CounterCardView
    {variant}
    {title}
    meta={shownMeta}
    entries={shownEntries}
    {today}
    {height}
  />
{:else}
  <MemoryShell {variant} {height}>
    {#if failed}
      <p class="nk-title m-auto truncate">{title}</p>
    {/if}
  </MemoryShell>
{/if}
