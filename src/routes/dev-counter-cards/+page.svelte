<script lang="ts">
  import { page } from "$app/state";
  import type { ComponentProps } from "svelte";
  import { masonry } from "$lib/attachments";
  import CounterMemory from "$lib/components/cards/CounterMemory.svelte";
  import CounterCardView from "$lib/components/MemoryCard/counter/CounterCardView.svelte";
  import { addDays } from "$lib/components/MemoryCard/counter/format";
  import LinkMemory from "$lib/components/cards/LinkMemory.svelte";
  import NoteMemory from "$lib/components/cards/NoteMemory.svelte";
  import PhotoMemory from "$lib/components/cards/PhotoMemory.svelte";
  import Streak from "$lib/components/cards/Streak.svelte";
  import TodoMemory from "$lib/components/cards/TodoMemory.svelte";
  import { memoryGridClass } from "$lib/runes/memoryGrid.svelte";
  import type { CounterMeta } from "$lib/types/counters";
  import {
    cardVariantFor,
    parseMemoryLayout,
    readColumnTracks,
    type CardVariant,
  } from "$lib/utils/memoryLayout";

  const TODAY = "2026-11-14";
  const HEIGHTS = { compact: 132, standard: 168 };
  const PHOTO =
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 400 300'><defs><linearGradient id='g' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#33466b'/><stop offset='.6' stop-color='#b5707a'/><stop offset='1' stop-color='#f0b27a'/></linearGradient></defs><rect width='400' height='300' fill='url(#g)'/><path d='M0 300V230c60-30 110-40 170-20 60 20 120 10 230-30v120z' fill='#1b1f2e'/></svg>`,
    );

  const layout = $derived(
    parseMemoryLayout(page.url.searchParams.get("layout")),
  );
  const labels = $derived(page.url.searchParams.get("labels") === "1");
  const stress = $derived(page.url.searchParams.get("stress") === "1");

  function makeMeta(partial: Partial<CounterMeta>): CounterMeta {
    return {
      memory_id: "preview",
      kind: "decrease",
      start_date: "2026-09-01",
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
      created_at: 0,
      updated_at: 0,
      ...partial,
    };
  }

  function counting(days: number, title: string, partial = {}) {
    return {
      title,
      meta: makeMeta({
        kind: "increase_auto",
        start_date: addDays(TODAY, -(days - 1)),
        ...partial,
      }),
    };
  }

  function converted(days: number, title: string, from: string) {
    const target = addDays(TODAY, -days);
    return {
      title,
      meta: makeMeta({
        kind: "increase_auto",
        start_date: target,
        origin_kind: "decrease",
        origin_start_date: from,
        origin_target_date: target,
        converted_at: 1,
      }),
    };
  }

  const states = {
    weeks: {
      title: "Moving to Lisbon",
      meta: makeMeta({ target_date: "2026-12-26" }),
    },
    tomorrow: {
      title: "Harvest supper",
      meta: makeMeta({ start_date: "2026-10-30", target_date: "2026-11-15" }),
    },
    today: {
      title: "Album release",
      meta: makeMeta({ start_date: "2026-10-01", target_date: TODAY }),
    },
    undated: { title: "Someday trip", meta: makeMeta({}) },
    passed: {
      title: "Passport renewal",
      meta: makeMeta({
        target_date: "2026-11-10",
        start_date: "2026-10-01",
        continue_as_since: 0,
      }),
    },
    converted1: converted(1, "Visa decision", "2026-08-20"),
    converted40: converted(40, "Moving day", "2026-06-01"),
    far: {
      title: "Sabbatical",
      meta: makeMeta({ start_date: "2026-05-01", target_date: "2027-06-02" }),
    },
    converted400: converted(400, "Left the old job", "2025-03-03"),
    since3: counting(3, "Mochi came home"),
    since400: counting(400, "We met"),
    since800: counting(800, "Quit coffee"),
  };

  type StateKey = keyof typeof states;

  const order: Array<
    | { counter: StateKey; n: number }
    | { other: "note" | "streak" | "todo" | "photo" | "link" | "note2" }
  > = [
    { other: "note" },
    { counter: "weeks", n: 1 },
    { counter: "tomorrow", n: 2 },
    { other: "streak" },
    { counter: "today", n: 3 },
    { other: "todo" },
    { counter: "undated", n: 4 },
    { counter: "converted1", n: 5 },
    { other: "photo" },
    { counter: "converted40", n: 6 },
    { other: "note2" },
    { counter: "since3", n: 7 },
    { other: "link" },
    { counter: "since400", n: 8 },
    { counter: "since800", n: 9 },
    { counter: "passed", n: 10 },
    { counter: "far", n: 11 },
    { counter: "converted400", n: 12 },
  ];

  type StressCase = {
    kind: "countdown" | "countup";
    title: string;
    props: { value: string } & Partial<ComponentProps<typeof CounterMemory>>;
  };

  const stressCases: StressCase[] = [
    {
      kind: "countdown",
      title: "Due today",
      props: { mode: "today", value: "Today", label: "Due", target: TODAY },
    },
    {
      kind: "countdown",
      title: "Passed",
      props: {
        mode: "passed",
        value: "Passed",
        label: "Due",
        target: "2026-11-10",
      },
    },
    {
      kind: "countdown",
      title: "Four digits until a very long title that cannot fit on one line",
      props: { value: "1234", label: "Days until", target: "2030-03-31" },
    },
    {
      kind: "countdown",
      title: "With tags",
      props: {
        value: "42",
        label: "Days until",
        target: "2026-12-26",
        tags: ["travel", "home", "someday"],
      },
    },
    {
      kind: "countup",
      title: "Four digits since",
      props: { value: "1234", label: "Days since", since: "2023-06-30" },
    },
    {
      kind: "countup",
      title: "Counted down across two years",
      props: {
        value: "614",
        label: "Days since",
        since: "2025-03-10",
        origin: { from: "2024-12-01", to: "2025-03-10" },
      },
    },
    {
      kind: "countup",
      title: "Converted last year",
      props: {
        value: "400",
        label: "Days since",
        since: "2025-10-10",
        origin: { from: "2025-03-03", to: "2025-10-10" },
      },
    },
  ];

  let grid = $state<HTMLElement | null>(null);
  let variant = $state<CardVariant>("compact");

  $effect(() => {
    const root = grid;
    if (!root) return;
    function measure() {
      const tracks = readColumnTracks(
        getComputedStyle(root!).gridTemplateColumns,
      );
      variant = cardVariantFor(tracks.width);
    }
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    measure();
    return () => observer.disconnect();
  });

  const week = [true, true, false, true, true, false, true];
</script>

<main class="min-h-screen p-3 text-white/90 sm:p-4" data-variant={variant}>
  {#if stress}
    <div class="flex flex-col gap-6" data-stress>
      {#each [168, 280, 400] as width (width)}
        {#each ["compact", "standard"] as shape (shape)}
          <section>
            <p class="mb-1 text-xs text-white/50">{width}px wide, {shape}</p>
            <div class="flex flex-wrap gap-2" style:width="{width * 4 + 24}px">
              {#each stressCases as item (item.title)}
                <div style:width="{width}px" data-state={item.title}>
                  <CounterMemory
                    kind={item.kind}
                    variant={shape as CardVariant}
                    height={HEIGHTS[shape as CardVariant]}
                    {...item.props}
                    title={item.title}
                    today={TODAY}
                  />
                </div>
              {/each}
            </div>
          </section>
        {/each}
      {/each}
    </div>
  {:else}
    <div bind:this={grid} class={memoryGridClass(layout)}>
      {#each order as entry, index (index)}
        <div
          class="memory-card relative mb-2"
          data-state={"counter" in entry ? entry.counter : entry.other}
          {@attach masonry({ rowHeight: 1, gap: 0 })}
        >
          {#if "counter" in entry}
            {@const sample = states[entry.counter]}
            <CounterCardView
              {variant}
              title={sample.title}
              meta={sample.meta}
              entries={[]}
              today={TODAY}
              height={HEIGHTS[variant]}
            />
            {#if labels}
              <span
                class="pointer-events-none absolute top-[3px] left-[3px] flex size-[14px] items-center justify-center rounded-full bg-white/80 text-[9px] font-bold text-black"
                >{entry.n}</span
              >
            {/if}
          {:else if entry.other === "note"}
            <NoteMemory
              {variant}
              title="Sourdough notes"
              body="Autolyse for an hour, fold every thirty minutes, bake at 240 with steam."
            />
          {:else if entry.other === "note2"}
            <NoteMemory
              {variant}
              title="Packing"
              body="Chargers, passport, the small camera, one good book."
            />
          {:else if entry.other === "streak"}
            <Streak
              {variant}
              value="843"
              title="Doing exercise"
              meta="Since Jan 1, 2022"
              streak={5}
              best={61}
              {week}
              today={TODAY}
              height={HEIGHTS[variant]}
            />
          {:else if entry.other === "todo"}
            <TodoMemory
              {variant}
              title="Before the trip"
              height={HEIGHTS[variant]}
              items={[
                { text: "Book the train", state: "done" },
                { text: "Print tickets", state: "open" },
                { text: "Water the plants", state: "open" },
              ]}
            />
          {:else if entry.other === "photo"}
            <PhotoMemory
              {variant}
              src={PHOTO}
              alt="Dusk"
              title="Dusk on the ridge"
              ratio="4 / 3"
            />
          {:else}
            <LinkMemory
              {variant}
              title="How a bridge is inspected"
              domain="example.org"
              description="A walk along the underside with two engineers."
            />
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</main>
