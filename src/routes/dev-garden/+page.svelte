<script lang="ts">
  import { page } from "$app/state";
  import type { CounterMeta } from "$lib/types/counters";
  import GardenStage, {
    type GardenPin,
  } from "$lib/components/MemoryDetail/backgrounds/GardenStage.svelte";
  import RoomCurtain from "$lib/components/MemoryDetail/backgrounds/RoomCurtain.svelte";
  import CounterAutomaticIncreaseView from "$lib/components/MemoryDetail/counter/CounterAutomaticIncreaseView.svelte";
  import { parseMotion } from "$lib/scene/sceneSettings";
  import { browserSeenStore } from "$lib/scene/room/seen";
  import { localDateString } from "$lib/db/counters";
  import {
    DEPTH_SWITCHES,
    depthProof,
    type DepthSwitch,
  } from "$lib/scene/garden/depth.svelte";

  const query = page.url.searchParams;
  const MEMORY_ID = "dev-garden";

  function isoDaysFromNow(days: number): string {
    const d = new Date();
    d.setDate(d.getDate() + days);
    return localDateString(d);
  }

  const frameParam = query.get("frame");
  const pinned: GardenPin | null =
    frameParam === null
      ? null
      : {
          frame: Number(frameParam),
          light:
            query.get("light") === null ? null : Number(query.get("light")),
        };
  const count = Number(query.get("days") ?? 15);
  const motion = query.get("motion") ? parseMotion(query.get("motion")) : null;
  const enabled =
    query.get("enabled") === null ? null : query.get("enabled") !== "off";
  const showsCounter = query.get("counter") !== "0" && !pinned;
  if (query.get("reset") === "1")
    browserSeenStore()?.removeItem(`nostuva:garden:${MEMORY_ID}`);

  for (const key of (query.get("depth") ?? "").split(",").filter(Boolean))
    if (DEPTH_SWITCHES.some(([name]) => name === key))
      depthProof.switches[key as DepthSwitch] = true;
  if (query.get("tilt")) {
    const [x, y] = query.get("tilt")!.split(":").map(Number);
    depthProof.tilt = [x, y];
  }

  let pin = $state<GardenPin | null>(pinned);
  const startDate = isoDaysFromNow(1 - count);
  const today = isoDaysFromNow(0);

  const meta: CounterMeta = {
    memory_id: MEMORY_ID,
    kind: "increase_auto",
    start_date: startDate,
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
  };

  $effect(() => {
    if (!pinned) return;
    document.documentElement.dataset.sceneReview = "";
    return () => delete document.documentElement.dataset.sceneReview;
  });

  Object.assign(window, { __gardenPin: (next: GardenPin) => (pin = next) });
</script>

<RoomCurtain initial={false} />
<GardenStage
  memoryId={MEMORY_ID}
  {startDate}
  {count}
  {today}
  {pin}
  fullResolution={!!pinned}
  motionOverride={motion}
  enabledOverride={enabled}
/>

{#if showsCounter}
  <div class="counter">
    <CounterAutomaticIncreaseView
      counterMeta={meta}
      memoryTitle={query.get("title") ?? "Quit coffee"}
      note={query.get("note")}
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
