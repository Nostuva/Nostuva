<script lang="ts">
  import { flushSync, onMount } from "svelte";
  import { localDateString } from "$lib/db/counters";
  import TimelineDayCell from "./TimelineDayCell.svelte";
  import TimelineMonthCell from "./TimelineMonthCell.svelte";
  import TimelineYearPill from "./TimelineYearPill.svelte";
  import { StripGestures } from "./stripGestures";
  import { StripMotion, easeOutCubic, easeOutQuart } from "./stripMotion";
  import {
    buildDayEntries,
    buildMonthEntries,
    centeredScroll,
    halfCellsFor,
    shouldSnapToToday,
    type TimelineUnit,
  } from "./timeline";

  interface Props {
    unit: TimelineUnit;
    startDate: string;
    targetDate: string;
    since?: boolean;
    grow?: number;
    today?: string;
  }

  let {
    unit,
    startDate,
    targetDate,
    since = false,
    grow = 1,
    today = localDateString(new Date()),
  }: Props = $props();

  const CELL_WIDTH = { days: 54, months: 66 } as const;
  const PILL_WIDTH = 40;
  const SETTLE_DELAY_MS = 120;
  const SNAP_MS = 250;
  const RECENTER_MS = 400;

  const cellWidth = $derived(Math.round(CELL_WIDTH[unit] * grow));

  let strip = $state<HTMLElement | null>(null);
  let viewportWidth = $state(window.innerWidth);
  let dragging = $state(false);

  let motion: StripMotion | null = null;
  let gestures: StripGestures | null = null;
  let settleTimer = 0;
  let extent = { scrollWidth: 0, clientWidth: 0 };
  let ready = false;

  const entries = $derived.by(() => {
    const range = {
      today,
      start: startDate,
      target: targetDate,
      halfCells: halfCellsFor(viewportWidth, cellWidth),
      since,
    };
    return unit === "days" ? buildDayEntries(range) : buildMonthEntries(range);
  });

  function reducedMotion(): boolean {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  function todayElement(): HTMLElement | null {
    return strip?.querySelector<HTMLElement>('[aria-current="date"]') ?? null;
  }

  function todayCenter(): number {
    const element = todayElement();
    return element ? element.offsetLeft + element.offsetWidth / 2 : 0;
  }

  function todayScroll(): number {
    return centeredScroll(todayCenter(), extent);
  }

  function measure(): void {
    if (!strip) return;
    extent = { scrollWidth: strip.scrollWidth, clientWidth: strip.clientWidth };
  }

  function isNearToday(): boolean {
    if (!strip) return false;
    return (
      Math.abs(todayCenter() - (strip.scrollLeft + extent.clientWidth / 2)) <=
      cellWidth * 1.5
    );
  }

  function glideTo(position: number, duration: number, easing = easeOutCubic) {
    motion?.tween(position, reducedMotion() ? 0 : duration, easing);
  }

  function settle(): void {
    if (!strip || !gestures || gestures.held || motion?.active) return;
    const snap = gestures.snapAllowed;
    gestures.reset();
    const viewportCenter = strip.scrollLeft + extent.clientWidth / 2;
    if (snap && shouldSnapToToday(todayCenter(), viewportCenter, cellWidth)) {
      glideTo(todayScroll(), SNAP_MS);
    }
  }

  function armSettle(): void {
    clearTimeout(settleTimer);
    settleTimer = window.setTimeout(settle, SETTLE_DELAY_MS);
  }

  function handleScroll(): void {
    armSettle();
  }

  function jumpTo(position: number, duration: number, easing = easeOutCubic) {
    gestures?.reset();
    glideTo(position, duration, easing);
  }

  export function recenter(): void {
    jumpTo(todayScroll(), RECENTER_MS, easeOutQuart);
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (!strip || !motion) return;
    if (event.key === "Home") {
      event.preventDefault();
      recenter();
      return;
    }
    const direction =
      event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (direction === 0) return;
    event.preventDefault();
    gestures?.reset();
    if (reducedMotion()) {
      strip.scrollLeft += direction * cellWidth;
      return;
    }
    motion.glideBy(direction * cellWidth);
  }

  function centerToday(): void {
    if (!strip) return;
    strip.scrollLeft = todayScroll();
  }

  function handleResize(): void {
    if (!strip) return;
    const wasCentered = Math.abs(strip.scrollLeft - todayScroll()) < 1;
    const offsetFromToday = todayCenter() - strip.scrollLeft;
    const measured = strip.clientWidth;
    if (
      halfCellsFor(measured, cellWidth) !==
      halfCellsFor(viewportWidth, cellWidth)
    ) {
      viewportWidth = measured;
      flushSync();
    }
    measure();
    strip.scrollLeft = wasCentered
      ? todayScroll()
      : todayCenter() - offsetFromToday;
  }

  $effect(() => {
    void entries;
    void cellWidth;
    if (!ready) return;
    measure();
    centerToday();
  });

  onMount(() => {
    if (!strip) return;
    motion = new StripMotion(strip, settle);
    gestures = new StripGestures(strip, motion, {
      isNearToday,
      onRelease: armSettle,
      onDragging: value => (dragging = value),
    });
    viewportWidth = strip.clientWidth;
    flushSync();
    measure();
    centerToday();
    const observer = new ResizeObserver(handleResize);
    observer.observe(strip);
    ready = true;
    return () => {
      observer.disconnect();
      gestures?.destroy();
      motion?.stop();
      clearTimeout(settleTimer);
    };
  });
</script>

<div
  class="timeline"
  style="--cell-width: {cellWidth}px; --pill-width: {PILL_WIDTH * grow}px;"
>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="strip no-scrollbar"
    class:dragging
    role="region"
    aria-label={since ? "Days since timeline" : "Countdown timeline"}
    tabindex="0"
    data-owns-arrows
    data-owns-swipe
    bind:this={strip}
    onscroll={handleScroll}
    onkeydown={handleKeydown}
  >
    <ol class="track">
      {#each entries as entry (entry.key)}
        {#if entry.kind === "day"}
          <TimelineDayCell cell={entry} />
        {:else if entry.kind === "pad"}
          <li class="pad" aria-hidden="true"></li>
        {:else if entry.kind === "month"}
          <TimelineMonthCell cell={entry} />
        {:else}
          <TimelineYearPill pill={entry} />
        {/if}
      {/each}
    </ol>
  </div>
</div>

<style>
  .timeline {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .strip {
    --glow-room: 2rem;
    --edge-fade: var(--strip-fade, 24px);
    position: relative;
    overflow-x: auto;
    overflow-y: hidden;
    margin: calc(-1 * var(--glow-room)) -1rem;
    padding: var(--glow-room) 0;
    touch-action: pan-x pan-y;
    will-change: scroll-position;
    overscroll-behavior-x: contain;
    user-select: none;
    -webkit-user-select: none;
    cursor: grab;
    pointer-events: none;
    mask-image: linear-gradient(
      to right,
      transparent,
      #000 var(--edge-fade),
      #000 calc(100% - var(--edge-fade)),
      transparent
    );
  }

  .strip.dragging {
    cursor: grabbing;
  }

  .strip:focus-visible {
    outline: 1px solid var(--cream-soft);
    outline-offset: calc(-0.75 * var(--glow-room));
    border-radius: 0.5rem;
  }

  .no-scrollbar {
    scrollbar-width: none;
  }

  .no-scrollbar::-webkit-scrollbar {
    display: none;
  }

  .pad {
    flex: none;
    width: var(--cell-width);
    list-style: none;
  }

  .track {
    display: flex;
    align-items: flex-start;
    width: max-content;
    margin: 0;
    padding: 0.4rem 0 0.2rem;
    pointer-events: auto;
  }

  @media (max-height: 479px) {
    .track {
      padding: 0.2rem 0 0.1rem;
    }
  }
</style>
