<script lang="ts">
  // Temporary visual-verification harness for counter pages (mock data, no DB).
  import { page } from "$app/state";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import CounterDecreaseView from "$lib/components/MemoryDetail/counter/CounterDecreaseView.svelte";
  import CounterManualIncreaseView from "$lib/components/MemoryDetail/counter/CounterManualIncreaseView.svelte";
  import CounterAutomaticIncreaseView from "$lib/components/MemoryDetail/counter/CounterAutomaticIncreaseView.svelte";
  import SceneBackground from "$lib/components/MemoryDetail/backgrounds/SceneBackground.svelte";
  import PlainBackground from "$lib/components/MemoryDetail/backgrounds/PlainBackground.svelte";
  import LotusPond from "$animations/LotusPond.svelte";
  import FrameProbe from "./FrameProbe.svelte";

  const view = $derived(page.url.searchParams.get("view") ?? "days");

  function isoDaysFromNow(days: number): string {
    const d = new Date();
    d.setDate(d.getDate() + days);
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, "0");
    const day = String(d.getDate()).padStart(2, "0");
    return `${y}-${m}-${day}`;
  }

  function makeMeta(partial: Partial<CounterMeta>): CounterMeta {
    return {
      memory_id: "dev",
      kind: "decrease",
      start_date: isoDaysFromNow(-47),
      target_date: null,
      total_count: 0,
      days_count: 0,
      current_streak: 0,
      best_streak: 0,
      last_increment_date: null,
      timezone: null,
      text_color: null,
      glow_color: null,
      scene: null,
      continue_as_since: 1,
      origin_kind: null,
      origin_start_date: null,
      origin_target_date: null,
      converted_at: null,
      created_at: Date.now(),
      updated_at: Date.now(),
      ...partial,
    };
  }

  const daysMeta = makeMeta({ target_date: isoDaysFromNow(19) });
  const monthsMeta = makeMeta({ target_date: isoDaysFromNow(240) });
  const daysLeft = $derived(Number(page.url.searchParams.get("left") ?? 19));
  const countdownMeta = $derived(
    makeMeta({ target_date: isoDaysFromNow(daysLeft) }),
  );
  const autoMeta = makeMeta({ kind: "increase_auto" });
  const manualMeta = makeMeta({
    kind: "increase_manual",
    total_count: 128,
    days_count: 47,
    current_streak: 23,
    best_streak: 31,
  });

  const NOTED_OFFSETS = [0, 4, 9, 13, 21, 30, 44];
  const GAP_OFFSETS = new Set([2, 5, 11, 12, 19, 27, 33, 34, 35, 48, 55]);

  const manualEntries: CounterEntry[] = Array.from(
    { length: 64 },
    (_, offset) => offset,
  )
    .filter(offset => !GAP_OFFSETS.has(offset))
    .map(offset => ({
      id: `dev-${offset}`,
      memory_id: "dev",
      entry_date: isoDaysFromNow(-offset),
      increment_count: offset === 0 ? 12 : 1 + ((offset * 7) % 9),
      note: NOTED_OFFSETS.includes(offset) ? `Note for day ${offset}` : null,
      created_at: Date.now(),
      updated_at: Date.now(),
    }));
</script>

{#if page.url.searchParams.has("probe")}
  <FrameProbe />
{/if}

{#if view === "days"}
  <SceneBackground />
  <section class="shell">
    <CounterDecreaseView memoryTitle="Trip to Japan" counterMeta={daysMeta} />
  </section>
{:else if view === "months"}
  <SceneBackground />
  <section class="shell">
    <CounterDecreaseView memoryTitle="Trip to Japan" counterMeta={monthsMeta} />
  </section>
{:else if view === "countdown"}
  <SceneBackground />
  <section class="shell">
    <CounterDecreaseView
      memoryTitle="Trip to Japan"
      counterMeta={countdownMeta}
    />
  </section>
{:else if view === "manual"}
  <LotusPond glowColor={manualMeta.glow_color ?? "#f59e0b"} />
  <section class="shell">
    <CounterManualIncreaseView
      memoryId="dev"
      memoryTitle="Morning Runs"
      counterMeta={manualMeta}
      counterEntries={manualEntries}
    />
  </section>
{:else}
  <PlainBackground />
  <section class="shell">
    <CounterAutomaticIncreaseView
      memoryTitle="Started Journaling"
      counterMeta={autoMeta}
    />
  </section>
{/if}

<style>
  .shell {
    position: relative;
    z-index: 10;
    display: flex;
    flex-direction: column;
    height: 100dvh;
    padding: 1rem;
    overflow: hidden;
  }
</style>
