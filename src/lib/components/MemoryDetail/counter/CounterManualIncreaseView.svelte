<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import Icon from "$lib/components/Icon.svelte";
  import { flame, star } from "$icons";
  import { formatDate } from "$lib/utils/formatDate";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import { computeCounterValue, localDateString } from "$lib/db/counters";
  import { memoryStore } from "$lib/memoryStore";
  import { resolveTextColor, resolveGlowColor } from "$lib/utils/counterColors";
  import { addDaysIso } from "$lib/utils/counterDays";
  import { requestCounterCalendarDay } from "$lib/runes/counterCalendar.svelte";
  import {
    clearPondScene,
    publishPondScene,
    sendPondRipple,
  } from "$animations/pondScene.svelte";
  import CounterValueHero from "./CounterValueHero.svelte";
  import WeekActivityStrip from "./WeekActivityStrip.svelte";
  import LotusTally from "./LotusTally.svelte";
  import CounterDayNote from "./CounterDayNote.svelte";

  interface Props {
    memoryId: string;
    memoryTitle?: string | null;
    counterMeta: CounterMeta;
    counterEntries: CounterEntry[];
    draft?: boolean;
    titleField?: Snippet;
    still?: boolean;
  }

  const POND_HISTORY_DAYS = 60;

  let {
    memoryId,
    memoryTitle,
    counterMeta,
    counterEntries,
    draft = false,
    titleField,
    still = false,
  }: Props = $props();

  let plusEl = $state<HTMLButtonElement | null>(null);
  let pulseCount = $state(0);
  let pendingWrites = $state(0);
  let writeQueue: Promise<void> = Promise.resolve();

  const todayIso = $derived(localDateString(new Date(), counterMeta.timezone));
  const todayEntry = $derived(
    counterEntries.find(entry => entry.entry_date === todayIso) ?? null,
  );
  const storedToday = $derived(todayEntry?.increment_count ?? 0);
  let shownToday = $state(untrack(() => storedToday));

  const value = $derived(
    computeCounterValue(counterMeta) + (shownToday - storedToday),
  );
  const daysWithTaps = $derived(
    counterMeta.days_count + (storedToday === 0 && shownToday > 0 ? 1 : 0),
  );
  const streakDigits = $derived(
    `${counterMeta.current_streak}${counterMeta.best_streak}${daysWithTaps}`
      .length,
  );
  const textColor = $derived(
    resolveTextColor(counterMeta.text_color, counterMeta.kind),
  );
  const glowColor = $derived(
    resolveGlowColor(counterMeta.glow_color, counterMeta.kind),
  );
  const pondHistory = $derived.by(() => {
    const oldest = addDaysIso(todayIso, -POND_HISTORY_DAYS);
    return counterEntries
      .filter(
        entry =>
          entry.entry_date < todayIso &&
          entry.entry_date >= oldest &&
          entry.increment_count > 0,
      )
      .map(entry => ({ date: entry.entry_date, count: entry.increment_count }));
  });

  $effect(() => {
    const stored = storedToday;
    if (pendingWrites === 0) shownToday = stored;
  });

  $effect(() => {
    if (!still) publishPondScene(memoryId, todayIso, shownToday, pondHistory);
  });

  const store = memoryStore();

  onDestroy(() => {
    if (!still) clearPondScene();
  });

  function formatDisplayDate(iso: string): string {
    return formatDate(iso, { year: "always" });
  }

  async function commitIncrement() {
    try {
      await store.counters.increment(memoryId);
      await store.refresh(memoryId);
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      logError(`Counter increment failed: ${message}`);
    } finally {
      pendingWrites -= 1;
      if (pendingWrites === 0) shownToday = storedToday;
    }
  }

  function handleIncrement() {
    shownToday += 1;
    pendingWrites += 1;
    pulseCount += 1;
    if (plusEl) {
      const box = plusEl.getBoundingClientRect();
      sendPondRipple(box.left + box.width / 2, box.top + box.height / 2);
    }
    writeQueue = writeQueue.then(commitIncrement);
  }
</script>

<div
  class="counter-view relative flex min-h-0 w-full flex-1 flex-col overflow-y-auto"
  class:fits={!draft}
  style="--text: {textColor}; --glow: {glowColor};"
>
  <div class="counter-body">
    <div class="counter-main">
      <header class="pt-1 text-center">
        {#if titleField}
          <h1 class="title" data-pond-keepout="text">{@render titleField()}</h1>
        {:else if memoryTitle}
          <h1 class="title" data-pond-keepout="text" data-copy="title">
            {memoryTitle}
          </h1>
        {/if}
        <p class="since" data-pond-keepout="text">
          since {formatDisplayDate(counterMeta.start_date)}
        </p>
      </header>

      <CounterValueHero label="Times" {value} {textColor} {glowColor} tube />

      {#if !draft}
        <div
          class="today-column relative flex flex-col items-center gap-4 px-2 pb-4"
        >
          <WeekActivityStrip
            {counterEntries}
            {daysWithTaps}
            {todayIso}
            startDate={counterMeta.start_date}
            {textColor}
            {glowColor}
            onSelectDay={requestCounterCalendarDay}
          />

          <div
            class="streak-row"
            data-pond-keepout="column:9"
            style="--digits: {streakDigits};"
          >
            <span class="streak-item">
              <span class="streak-value tabular-nums">
                {counterMeta.current_streak}
              </span>
              <span class="streak-lbl">day streak</span>
              <span class="streak-icon flame"
                ><Icon icon={flame} class="size-5" /></span
              >
            </span>
            <span class="streak-divider"></span>
            <span class="streak-item">
              <span class="streak-icon"
                ><Icon icon={star} class="size-5" /></span
              >
              <span class="streak-value tabular-nums">
                {counterMeta.best_streak}
              </span>
              <span class="streak-lbl">best</span>
            </span>
            <span class="streak-divider streak-total"></span>
            <span class="streak-item streak-total">
              <span class="streak-value tabular-nums">{daysWithTaps}</span>
              <span class="streak-lbl">days</span>
            </span>
          </div>

          <div class="today">
            <p class="today-line" data-pond-keepout="column:5.5">
              <span class="times">×</span>
              <span class="today-count tabular-nums">{shownToday}</span>
              <span class="today-lbl">today</span>
            </p>
            <LotusTally count={shownToday} {textColor} {glowColor} reserve />
            <span class="pond-reserve" data-pond-keepout aria-hidden="true"
            ></span>
          </div>

          <CounterDayNote
            {memoryId}
            date={todayIso}
            note={todayEntry?.note ?? null}
            {textColor}
            {glowColor}
          />
        </div>
      {/if}
    </div>

    <div class="counter-spacer flex-1"></div>

    <div class="counter-action">
      <div class="plus-row relative flex justify-center pb-5" inert={draft}>
        <button
          bind:this={plusEl}
          type="button"
          class="counter-plus"
          data-pond-keepout
          onclick={handleIncrement}
          aria-label="Increment counter"
        >
          {#key pulseCount}
            {#if pulseCount > 0}<span class="pulse" aria-hidden="true"
              ></span>{/if}
          {/key}
          <svg viewBox="0 0 40 40" class="plus-mark" aria-hidden="true">
            <path d="M20 6v28M6 20h28" />
          </svg>
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .title {
    font-family: var(--font-sans);
    font-size: 1.65rem;
    font-weight: 300;
    letter-spacing: 0.015em;
    color: rgba(255, 255, 255, 0.95);
    text-wrap: balance;
  }

  .since {
    margin-top: 0.25rem;
    font-size: 0.82rem;
    color: rgba(255, 255, 255, 0.7);
  }

  .streak-row {
    display: flex;
    align-items: center;
    gap: 1.15rem;
  }

  .streak-item {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .streak-value {
    font-family: var(--font-serif);
    font-size: 1.85rem;
    line-height: 1;
    color: var(--text);
    text-shadow: 0 0 14px color-mix(in srgb, var(--glow) 35%, transparent);
  }

  .streak-lbl {
    font-size: 0.92rem;
    color: rgba(255, 255, 255, 0.78);
  }

  .streak-icon {
    display: flex;
    color: color-mix(in srgb, var(--glow) 65%, #ffd68a);
    filter: drop-shadow(
      0 0 6px color-mix(in srgb, var(--glow) 55%, transparent)
    );
  }

  .streak-divider {
    width: 1px;
    height: 1.9rem;
    background: rgba(255, 255, 255, 0.14);
  }

  .today {
    position: relative;
    display: flex;
    align-self: stretch;
    flex-direction: column;
    align-items: center;
    gap: 0.85rem;
  }

  .pond-reserve {
    position: absolute;
    top: 2.25rem;
    left: 50%;
    width: min(24.5rem, 100%);
    height: 9.5rem;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .today-line {
    display: flex;
    align-items: baseline;
    gap: 0.45rem;
  }

  .times {
    font-size: 1.2rem;
    color: color-mix(in srgb, var(--glow) 70%, #ffe2ae);
  }

  .today-count {
    font-family: var(--font-serif);
    font-size: 2.25rem;
    line-height: 1;
    color: var(--text);
    text-shadow: 0 0 14px color-mix(in srgb, var(--glow) 35%, transparent);
  }

  .today-lbl {
    font-size: 1.05rem;
    color: rgba(255, 255, 255, 0.85);
  }

  .counter-plus {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 5rem;
    height: 5rem;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, var(--glow) 40%, #ffdcae);
    color: color-mix(in srgb, var(--glow) 35%, #ffe9c8);
    background: radial-gradient(
      circle at 50% 50%,
      color-mix(in srgb, var(--glow) 16%, transparent) 0%,
      transparent 72%
    );
    box-shadow:
      0 0 8px color-mix(in srgb, var(--glow) 60%, transparent),
      0 0 26px color-mix(in srgb, var(--glow) 34%, transparent),
      0 0 60px color-mix(in srgb, var(--glow) 18%, transparent),
      inset 0 0 18px color-mix(in srgb, var(--glow) 18%, transparent);
    transition:
      transform 120ms cubic-bezier(0.16, 1, 0.3, 1),
      box-shadow 120ms;
    touch-action: manipulation;
  }

  .counter-plus:hover {
    transform: scale(1.03);
  }

  .counter-plus:active {
    transform: scale(0.92);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--glow) 90%, transparent),
      0 0 38px color-mix(in srgb, var(--glow) 60%, transparent),
      0 0 80px color-mix(in srgb, var(--glow) 32%, transparent),
      inset 0 0 26px color-mix(in srgb, var(--glow) 34%, transparent);
  }

  .counter-plus:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--glow) 80%, #fff);
    outline-offset: 4px;
  }

  .plus-mark {
    width: 2.2rem;
    height: 2.2rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    pointer-events: none;
    filter: drop-shadow(
      0 0 4px color-mix(in srgb, var(--glow) 70%, transparent)
    );
  }

  .pulse {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    outline: 1.5px solid color-mix(in srgb, var(--glow) 70%, #ffe9c8);
    outline-offset: 0;
    pointer-events: none;
    animation: plus-pulse 720ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes plus-pulse {
    from {
      opacity: 0.9;
      outline-offset: 0;
    }
    to {
      opacity: 0;
      outline-offset: 1.8rem;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
      opacity: 0;
    }
  }

  .counter-view.fits {
    container-type: size;
    container-name: counter;
    --room: calc(100cqh - 395px);
  }

  .counter-view.fits .counter-main > header {
    padding-top: clamp(0px, calc(0px + var(--room) * 0.0131), 4px);
  }

  .fits .title {
    font-size: clamp(20px, calc(20px + var(--room) * 0.021), 26.4px);
  }

  .counter-view.fits :global(.counter-hero) {
    padding-top: clamp(2px, calc(2px + var(--room) * 0.0721), 24px);
    padding-bottom: clamp(0px, calc(0px + var(--room) * 0.0393), 12px);
  }

  .counter-view.fits :global(.counter-hero .neon-value) {
    font-size: clamp(
      3rem,
      min(26vw, 15.5dvh, clamp(48px, calc(48px + var(--room) * 0.341), 152px)),
      9.5rem
    );
  }

  .fits .today-column {
    gap: clamp(5px, calc(5px + var(--room) * 0.0361), 16px);
    padding-bottom: clamp(0px, calc(0px + var(--room) * 0.0525), 16px);
  }

  .counter-view.fits :global(.week-strip .day) {
    gap: clamp(3px, calc(3px + var(--room) * 0.0269), 11.2px);
    padding-top: clamp(1px, calc(1px + var(--room) * 0.0151), 5.6px);
    padding-bottom: clamp(1px, calc(1px + var(--room) * 0.023), 8px);
  }

  .fits .streak-value {
    font-size: clamp(20px, calc(20px + var(--room) * 0.0315), 29.6px);
  }

  .fits .streak-row {
    gap: clamp(8px, calc(8px + var(--room) * 0.0341), 18.4px);
  }

  .fits .today {
    gap: clamp(2px, calc(2px + var(--room) * 0.038), 13.6px);
    --tally-size: clamp(26px, calc(26px + var(--room) * 0.0564), 43.2px);
  }

  .fits .today-count {
    font-size: clamp(25px, calc(25px + var(--room) * 0.0361), 36px);
  }

  .fits .counter-plus {
    width: clamp(56px, calc(56px + var(--room) * 0.0787), 80px);
    height: clamp(56px, calc(56px + var(--room) * 0.0787), 80px);
  }

  .fits .plus-row {
    padding-bottom: clamp(6px, calc(6px + var(--room) * 0.0459), 20px);
  }

  .streak-total {
    display: none;
  }

  @container counter (max-height: 759.98px) {
    .streak-total {
      display: flex;
    }

    .counter-view.fits :global(.week-strip .total) {
      display: none;
    }

    .fits .streak-row {
      --row-size: clamp(20px, calc(20px + var(--room) * 0.0315), 29.6px);
      height: calc(var(--row-size) * 1.3);
      font-size: min(
        var(--row-size),
        calc((100cqw - 18px) / (0.56 * var(--digits) + 11.8))
      );
      gap: 0.5em;
      white-space: nowrap;
    }

    .fits .streak-item {
      gap: 0.3em;
    }

    .fits .streak-icon {
      width: 0.9em;
    }

    .fits .streak-value {
      font-size: 1em;
    }

    .fits .streak-lbl {
      font-size: 0.62em;
    }

    .fits .streak-icon :global(svg) {
      width: 0.9em;
      height: 0.9em;
    }
  }

  .counter-body {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
  }

  .counter-main {
    display: flex;
    flex-direction: column;
  }

  @container counter (orientation: landscape) and (max-height: 420px) {
    .counter-body {
      flex-direction: row;
      align-items: flex-start;
    }

    .counter-main {
      flex: 1 1 auto;
      min-width: 0;
    }

    .counter-spacer {
      display: none;
    }

    .counter-action {
      position: sticky;
      top: 0;
      display: flex;
      flex: 0 0 auto;
      align-items: center;
      height: 100cqh;
      padding-inline: 1rem 0.75rem;
    }

    .counter-action .plus-row {
      padding-bottom: 0;
    }
  }
</style>
