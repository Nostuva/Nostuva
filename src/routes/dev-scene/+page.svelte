<script lang="ts">
  import { page } from "$app/state";
  import type { CounterMeta } from "$lib/types/counters";
  import RoomStage, {
    type RoomPin,
  } from "$lib/components/MemoryDetail/backgrounds/RoomStage.svelte";
  import CounterDecreaseView from "$lib/components/MemoryDetail/counter/CounterDecreaseView.svelte";
  import { parseMotion } from "$lib/scene/sceneSettings";
  import { browserSeenStore, forgetArrival } from "$lib/scene/room/seen";
  import type { RoomPhase } from "$lib/scene/room/phase";

  const query = page.url.searchParams;
  const MEMORY_ID = "dev-scene";

  function isoDaysFromNow(days: number): string {
    const d = new Date();
    d.setDate(d.getDate() + days);
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, "0");
    const day = String(d.getDate()).padStart(2, "0");
    return `${y}-${m}-${day}`;
  }

  const phaseParam = query.get("phase");
  const pinned: RoomPin | null =
    phaseParam === "waiting" ||
    phaseParam === "arrival" ||
    phaseParam === "resting"
      ? {
          phase: phaseParam as RoomPhase,
          seconds: Number(query.get("t") ?? 0),
          arrivalFrame: Number(query.get("frame") ?? 0),
          restSeconds: Number(query.get("rest") ?? 0),
          variant:
            (query.get("variant") as RoomPin["variant"] | null) ?? "room",
          veil: {
            darkness: Number(query.get("darkness") ?? 0),
            cover: Number(query.get("cover") ?? 0),
          },
        }
      : null;
  const days = Number(query.get("days") ?? 23);
  const showsCounter = query.get("counter") !== "0" && !pinned;
  const motion = query.get("motion") ? parseMotion(query.get("motion")) : null;
  const enabled =
    query.get("enabled") === null ? null : query.get("enabled") !== "off";
  let converted = $state(query.get("converted") === "1");
  if (query.get("reset") === "1") {
    forgetArrival(browserSeenStore(), MEMORY_ID);
    browserSeenStore()?.removeItem(`nostuva:room-after:${MEMORY_ID}`);
  }

  let pin = $state<RoomPin | null>(pinned);
  const targetDate = isoDaysFromNow(days);

  const meta: CounterMeta = {
    memory_id: MEMORY_ID,
    kind: "decrease",
    start_date: isoDaysFromNow(-47),
    target_date: targetDate,
    total_count: 0,
    days_count: 0,
    current_streak: 0,
    best_streak: 0,
    last_increment_date: null,
    timezone: null,
    text_color: null,
    glow_color: null,
    scene: "room",
    continue_as_since: 1,
    origin_kind: null,
    origin_start_date: null,
    origin_target_date: null,
    converted_at: null,
    created_at: Date.now(),
    updated_at: Date.now(),
  };

  $effect(() => {
    if (!pinned) return;
    document.documentElement.dataset.sceneReview = "";
    return () => delete document.documentElement.dataset.sceneReview;
  });

  Object.assign(window, {
    __roomPin: (next: RoomPin) => (pin = next),
    __roomConvert: (on: boolean) => (converted = on),
  });
</script>

<RoomStage
  memoryId={MEMORY_ID}
  {targetDate}
  count={Math.max(0, days)}
  undated={converted}
  {converted}
  originDate={converted ? isoDaysFromNow(-1) : null}
  {pin}
  fullResolution={!!pinned}
  grain={query.get("grain") !== "0"}
  motionOverride={motion}
  enabledOverride={enabled}
/>

{#if showsCounter}
  <div class="counter">
    <CounterDecreaseView
      counterMeta={meta}
      memoryTitle={query.get("title") ?? "Kyoto with Mio"}
      portal={false}
    />
  </div>
{/if}

<style>
  :global(html[data-scene-review] .notice-stack) {
    display: none !important;
  }

  .counter {
    position: fixed;
    inset: 0;
    z-index: 1;
    display: flex;
    flex-direction: column;
  }
</style>
