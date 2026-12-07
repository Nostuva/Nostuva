<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { format } from "date-fns";
  import {
    HIGH_ACTIVITY_TAPS,
    addDaysIso,
    addMonthsIso,
    monthCells,
    monthIndex,
    parseIso,
    shiftMonth,
    toIso,
  } from "$lib/utils/counterDays";
  import {
    plainDateFormatter,
    weekdayName,
    type DateFormatter,
  } from "./Shell/dateMenuModel";

  export interface DayMark {
    count: number;
    hasNote: boolean;
  }

  interface Props {
    value?: string | null;
    anchor?: string | null;
    min?: string | null;
    max?: string | null;
    todayIso?: string;
    active?: boolean;
    marks?: (iso: string) => DayMark;
    accepts?: (iso: string) => boolean;
    keysFrom?: HTMLElement | null;
    formatDate?: DateFormatter;
    onStepMonth?: (step: -1 | 1) => void;
    tint?: string;
    monthdays?: number[];
    footer?: Snippet;
    onSelect?: (iso: string) => void;
    onToggleMonthday?: (day: number) => void;
    onEscape?: () => void;
    onDone?: () => void;
  }

  let {
    value = null,
    anchor = null,
    min = null,
    max = null,
    todayIso = toIso(new Date()),
    active = true,
    marks,
    accepts,
    keysFrom = null,
    formatDate,
    onStepMonth,
    tint = "var(--nk-cyan)",
    monthdays,
    footer,
    onSelect,
    onToggleMonthday,
    onEscape,
    onDone,
  }: Props = $props();

  const INPUT_KEYS_ALWAYS = ["ArrowUp", "ArrowDown", "PageUp", "PageDown"];
  const INPUT_KEYS_WITH_CURSOR = ["ArrowLeft", "ArrowRight", "Enter"];
  const DAY_LABELS = ["M", "T", "W", "T", "F", "S", "S"];
  const MONTH_DAYS = Array.from({ length: 31 }, (_, i) => i + 1);
  const MAX_SKIPPED_STEPS = 62;
  const LOCK_DISTANCE = 8;
  const COMMIT_SHARE = 0.32;
  const PROJECTION_MS = 220;
  const EASE = "cubic-bezier(0.22, 1, 0.36, 1)";

  let viewportEl = $state<HTMLElement | null>(null);
  let viewYear = $state(new Date().getFullYear());
  let viewMonth = $state(new Date().getMonth());
  let cursor = $state<string | null>(null);
  let picked = $state<string | null>(null);
  let dayCursor = $state<number | null>(null);
  let pickedDay = $state<number | null>(null);
  let offset = $state(0);
  let transitionMs = $state(0);
  let dragging = $state(false);

  let startX = 0;
  let startY = 0;
  let pointerId: number | null = null;
  let samples: Array<{ x: number; t: number }> = [];
  let settleTimer: ReturnType<typeof setTimeout> | null = null;
  let settlingStep: -1 | 1 | null = null;
  let wasActive = false;

  const dateText = $derived(
    formatDate ?? plainDateFormatter(parseIso(todayIso).getFullYear()),
  );
  const choosingDays = $derived(monthdays !== undefined);
  const viewIndex = $derived(viewYear * 12 + viewMonth);
  const canGoPrevious = $derived(min === null || viewIndex > monthIndex(min));
  const canGoNext = $derived(max === null || viewIndex < monthIndex(max));
  const todayAllowed = $derived(!isDisabled(todayIso));
  const monthTitle = $derived(
    format(new Date(viewYear, viewMonth, 1), "MMMM yyyy"),
  );
  const panes = $derived(
    ([-1, 0, 1] as const).map(step => {
      const target = shiftMonth(viewYear, viewMonth, step);
      return { step, ...target, cells: monthCells(target.year, target.month) };
    }),
  );

  $effect(() => {
    const isActive = active;
    untrack(() => {
      if (isActive && !wasActive) reveal();
      wasActive = isActive;
    });
  });

  $effect(() => {
    void value;
    picked = null;
  });

  $effect(() => {
    if (!active) return;
    window.addEventListener("keydown", ownKeys, true);
    return () => window.removeEventListener("keydown", ownKeys, true);
  });

  onDestroy(() => {
    if (settleTimer !== null) clearTimeout(settleTimer);
  });

  function isDisabled(iso: string): boolean {
    return (
      (min !== null && iso < min) || (max !== null && iso > max) || refuses(iso)
    );
  }

  function clamp(iso: string): string {
    if (min !== null && iso < min) return min;
    if (max !== null && iso > max) return max;
    return iso;
  }

  function reveal() {
    cursor = null;
    picked = null;
    dayCursor = null;
    pickedDay = null;
    showMonthOf(clamp(anchor ?? value ?? todayIso));
  }

  function showMonthOf(iso: string) {
    const date = parseIso(iso);
    viewYear = date.getFullYear();
    viewMonth = date.getMonth();
  }

  function reducedMotion(): boolean {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  function canMove(step: -1 | 1): boolean {
    return step === -1 ? canGoPrevious : canGoNext;
  }

  function finishSettle() {
    if (settleTimer !== null) clearTimeout(settleTimer);
    settleTimer = null;
    const step = settlingStep;
    settlingStep = null;
    transitionMs = 0;
    offset = 0;
    if (step !== null) {
      const target = shiftMonth(viewYear, viewMonth, step);
      viewYear = target.year;
      viewMonth = target.month;
    }
  }

  function settle(step: -1 | 1 | 0, velocity = 0) {
    const width = viewportEl?.clientWidth ?? 320;
    const destination = step === 0 ? 0 : -step * width;
    const remaining = Math.abs(destination - offset);
    const speed = Math.max(Math.abs(velocity), 0.9);
    const duration = reducedMotion()
      ? 0
      : Math.min(300, Math.max(180, remaining / speed));
    settlingStep = step === 0 ? null : step;
    transitionMs = duration;
    offset = destination;
    if (settleTimer !== null) clearTimeout(settleTimer);
    settleTimer = setTimeout(finishSettle, duration + 30);
  }

  function goToMonth(step: -1 | 1, velocity = 0) {
    if (onStepMonth) {
      settle(0, velocity);
      onStepMonth(step);
      return;
    }
    settle(step, velocity);
  }

  export function move(step: -1 | 1) {
    if (settlingStep !== null) finishSettle();
    if (!canMove(step)) return;
    goToMonth(step);
  }

  function handlePointerDown(event: PointerEvent) {
    if (event.pointerType === "mouse" || !event.isPrimary) return;
    if (settlingStep !== null) finishSettle();
    pointerId = event.pointerId;
    startX = event.clientX;
    startY = event.clientY;
    samples = [{ x: event.clientX, t: event.timeStamp }];
  }

  function handlePointerMove(event: PointerEvent) {
    if (pointerId !== event.pointerId) return;
    const dx = event.clientX - startX;
    const dy = event.clientY - startY;
    if (!dragging) {
      if (Math.abs(dx) < LOCK_DISTANCE) return;
      if (Math.abs(dx) < Math.abs(dy) * 1.2) {
        pointerId = null;
        return;
      }
      dragging = true;
      transitionMs = 0;
      viewportEl?.setPointerCapture(event.pointerId);
    }
    samples.push({ x: event.clientX, t: event.timeStamp });
    if (samples.length > 6) samples.shift();
    const step = dx < 0 ? 1 : -1;
    offset = canMove(step) ? dx : dx * 0.28;
  }

  function handlePointerEnd(event: PointerEvent) {
    if (pointerId !== event.pointerId) return;
    pointerId = null;
    if (!dragging) return;
    dragging = false;
    const first = samples[0];
    const last = samples[samples.length - 1];
    const elapsed = Math.max(1, last.t - first.t);
    const velocity = (last.x - first.x) / elapsed;
    const width = viewportEl?.clientWidth ?? 320;
    const projected = offset + velocity * PROJECTION_MS;
    const step: -1 | 0 | 1 =
      projected < -width * COMMIT_SHARE
        ? 1
        : projected > width * COMMIT_SHARE
          ? -1
          : 0;
    if (step !== 0 && canMove(step)) goToMonth(step, velocity);
    else settle(0, velocity);
  }

  function choose(iso: string) {
    if (isDisabled(iso)) return;
    picked = iso;
    onSelect?.(iso);
  }

  function choosePointed(iso: string) {
    if (isDisabled(iso)) return;
    cursor = null;
    choose(iso);
  }

  function chooseToday() {
    cursor = null;
    showMonthOf(todayIso);
    choose(todayIso);
  }

  function togglePointedDay(day: number) {
    dayCursor = null;
    pickedDay = day;
    onToggleMonthday?.(day);
  }

  function moveCursor(next: string) {
    const target = clamp(next);
    const delta = monthIndex(target) - viewIndex;
    cursor = target;
    if (delta === 1 || delta === -1) move(delta);
    else if (delta !== 0) showMonthOf(target);
  }

  function cursorOrAnchor(): string {
    return cursor ?? clamp(picked ?? value ?? anchor ?? todayIso);
  }

  function startOfWeek(iso: string): string {
    return addDaysIso(iso, -((parseIso(iso).getDay() + 6) % 7));
  }

  function stepToAccepted(from: string, days: number): string {
    let target = addDaysIso(from, days);
    for (let step = 0; step < MAX_SKIPPED_STEPS && refuses(target); step++) {
      target = addDaysIso(target, days);
    }
    return refuses(target) ? from : target;
  }

  function refuses(iso: string): boolean {
    return accepts !== undefined && !accepts(iso);
  }

  function firstDayUnderCursor(): string {
    const start = cursorOrAnchor();
    return refuses(start) ? stepToAccepted(start, 1) : start;
  }

  function acceptedOrNull(iso: string): string | null {
    return refuses(iso) ? null : iso;
  }

  function startsCursor(key: string): boolean {
    return keysFrom !== null && cursor === null && key.startsWith("Arrow");
  }

  function dateKeyTarget(key: string): string | null {
    if (startsCursor(key)) return firstDayUnderCursor();
    const from = cursorOrAnchor();
    switch (key) {
      case "ArrowLeft":
        return stepToAccepted(from, -1);
      case "ArrowRight":
        return stepToAccepted(from, 1);
      case "ArrowUp":
        return stepToAccepted(from, -7);
      case "ArrowDown":
        return stepToAccepted(from, 7);
      case "PageUp":
        return addMonthsIso(from, -1);
      case "PageDown":
        return addMonthsIso(from, 1);
      case "Home":
        return acceptedOrNull(startOfWeek(from));
      case "End":
        return acceptedOrNull(addDaysIso(startOfWeek(from), 6));
      default:
        return null;
    }
  }

  function dayKeyTarget(key: string): number | null {
    const from = dayCursor ?? pickedDay ?? 1;
    switch (key) {
      case "ArrowLeft":
        return Math.max(1, from - 1);
      case "ArrowRight":
        return Math.min(31, from + 1);
      case "ArrowUp":
        return Math.max(1, from - 7);
      case "ArrowDown":
        return Math.min(31, from + 7);
      case "Home":
        return 1;
      case "End":
        return 31;
      default:
        return null;
    }
  }

  function ownKeys(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (!onEscape) return;
      event.preventDefault();
      event.stopPropagation();
      onEscape();
      return;
    }
    if (leavesKeyToField(event)) return;
    const owned = choosingDays
      ? handleDaysKeydown(event)
      : handleDateKeydown(event);
    if (owned) event.stopPropagation();
  }

  function leavesKeyToField(event: KeyboardEvent): boolean {
    if (!(event.target instanceof HTMLElement)) return false;
    if (keysFrom?.contains(event.target)) return !takesKeyFromInput(event.key);
    return !!event.target.closest("textarea, input, select");
  }

  function takesKeyFromInput(key: string): boolean {
    if (INPUT_KEYS_ALWAYS.includes(key)) return true;
    return cursor !== null && INPUT_KEYS_WITH_CURSOR.includes(key);
  }

  function stepMonthFromKey(event: KeyboardEvent): boolean {
    if (!onStepMonth) return false;
    if (event.key !== "PageUp" && event.key !== "PageDown") return false;
    event.preventDefault();
    move(event.key === "PageUp" ? -1 : 1);
    return true;
  }

  function handleDateKeydown(event: KeyboardEvent): boolean {
    if (stepMonthFromKey(event)) return true;
    const target = dateKeyTarget(event.key);
    if (target !== null) {
      event.preventDefault();
      moveCursor(target);
      return true;
    }
    if (event.key !== "Enter") return false;
    if (refuses(cursorOrAnchor())) return false;
    if (!pressesButton(event)) {
      event.preventDefault();
      choose(cursorOrAnchor());
    }
    return true;
  }

  function handleDaysKeydown(event: KeyboardEvent): boolean {
    const target = dayKeyTarget(event.key);
    if (target !== null) {
      event.preventDefault();
      dayCursor = target;
      return true;
    }
    if (event.key !== "Enter") return false;
    if (!pressesButton(event)) {
      event.preventDefault();
      if (dayCursor !== null) onToggleMonthday?.(dayCursor);
    }
    return true;
  }

  function pressesButton(event: KeyboardEvent): boolean {
    return (
      event.target instanceof HTMLElement && !!event.target.closest("button")
    );
  }

  function ariaLabel(iso: string, mark: DayMark | null): string {
    if (!mark) {
      return `${weekdayName(iso)}, ${dateText(iso, { year: "always" })}`;
    }
    const date = dateText(iso, { year: "unlessCurrent" });
    const taps = `${mark.count} ${mark.count === 1 ? "tap" : "taps"}`;
    return `${date}, ${taps}${mark.hasNote ? ", has a note" : ""}`;
  }
</script>

<div class="calendar" style:--mark-tint={tint}>
  {#if choosingDays}
    <div class="month-days">
      {#each MONTH_DAYS as day (day)}
        {@const chosen = monthdays?.includes(day) ?? false}
        <button
          type="button"
          class="cell"
          class:selected={chosen}
          class:cursor={dayCursor === day}
          aria-label={`Day ${day} of the month`}
          aria-pressed={chosen}
          tabindex="-1"
          onmousedown={event => event.preventDefault()}
          onclick={() => togglePointedDay(day)}
        >
          <span class="num tabular-nums">{day}</span>
        </button>
      {/each}
    </div>
  {:else}
    <header class="head">
      <h3 class="month">{monthTitle}</h3>
      <div class="nav">
        <button
          type="button"
          class="nav-btn"
          disabled={!canGoPrevious}
          onclick={() => move(-1)}
          aria-label="Previous month"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"
            ><path d="M15 5l-7 7 7 7" /></svg
          >
        </button>
        <button
          type="button"
          class="nav-btn"
          disabled={!canGoNext}
          onclick={() => move(1)}
          aria-label="Next month"
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"
            ><path d="M9 5l7 7-7 7" /></svg
          >
        </button>
      </div>
    </header>

    <div class="dow-row" aria-hidden="true">
      {#each DAY_LABELS as label, i (i)}
        <span class="dow">{label}</span>
      {/each}
    </div>

    <div
      bind:this={viewportEl}
      class="viewport"
      role="presentation"
      data-owns-swipe
      data-owns-arrows
      onpointerdown={handlePointerDown}
      onpointermove={handlePointerMove}
      onpointerup={handlePointerEnd}
      onpointercancel={handlePointerEnd}
    >
      <div
        class="track"
        style="transform: translate3d(calc(-33.3333% + {offset}px), 0, 0); transition: {transitionMs >
        0
          ? `transform ${transitionMs}ms ${EASE}`
          : 'none'};"
      >
        {#each panes as pane (pane.step)}
          <div class="pane" aria-hidden={pane.step !== 0}>
            {#each pane.cells as cell, i (i)}
              {#if cell === null}
                <span></span>
              {:else}
                {@const mark = marks?.(cell.iso) ?? null}
                {@const disabled = isDisabled(cell.iso)}
                <button
                  type="button"
                  class="cell"
                  class:selected={value === cell.iso}
                  class:cursor={cursor === cell.iso}
                  class:today={cell.iso === todayIso}
                  class:dim={disabled}
                  aria-disabled={disabled}
                  aria-label={ariaLabel(cell.iso, mark)}
                  aria-pressed={value === cell.iso}
                  aria-current={cell.iso === todayIso ? "date" : undefined}
                  tabindex="-1"
                  onmousedown={event => event.preventDefault()}
                  onclick={() => choosePointed(cell.iso)}
                >
                  <span class="num tabular-nums">
                    {cell.day}
                    {#if mark?.hasNote}<span class="note-dot"></span>{/if}
                  </span>
                  {#if mark && mark.count >= HIGH_ACTIVITY_TAPS}
                    <span class="dot big"></span>
                  {:else if mark && mark.count > 0}
                    <span class="dot small"></span>
                  {/if}
                </button>
              {/if}
            {/each}
          </div>
        {/each}
      </div>
    </div>
  {/if}

  {#if choosingDays || accepts === undefined}
    <footer class="foot">
      {#if choosingDays}
        <button type="button" class="pill" onclick={() => onDone?.()}>
          Done
        </button>
      {:else}
        <button
          type="button"
          class="pill"
          disabled={!todayAllowed}
          onclick={chooseToday}
        >
          Today
        </button>
      {/if}
    </footer>
  {/if}

  {#if footer}
    <div class="lower">{@render footer()}</div>
  {:else if marks}
    <div class="lower">
      <div class="legend">
        <span class="legend-item">
          <span class="legend-dot logged"></span>Logged
        </span>
        <span class="legend-item">
          <span class="legend-dot high"></span>High activity
        </span>
        <span class="legend-item">
          <span class="legend-dot note"></span>Note written
        </span>
      </div>
    </div>
  {/if}
</div>

<style>
  .calendar {
    --mark-core: color-mix(in srgb, var(--mark-tint) 45%, white);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.15rem 0.15rem 0.7rem;
  }

  .month {
    font-family: var(--font-sans);
    font-size: 1.2rem;
    font-weight: 500;
    color: rgb(255 255 255 / 0.96);
  }

  .nav {
    display: flex;
    gap: 0.25rem;
  }

  .nav-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    border-radius: 50%;
    color: rgb(255 255 255 / 0.92);
    transition:
      background 150ms,
      opacity 150ms;
  }

  .nav-btn svg {
    width: 1.35rem;
    height: 1.35rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .nav-btn:not(:disabled):hover {
    background: rgb(255 255 255 / 0.08);
  }

  .nav-btn:disabled {
    opacity: 0.28;
  }

  .nav-btn:focus-visible,
  .pill:focus-visible {
    outline: 1.5px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  .dow-row {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    padding-bottom: 0.35rem;
  }

  .dow {
    text-align: center;
    font-size: 0.72rem;
    letter-spacing: 0.08em;
    color: rgb(255 255 255 / 0.72);
  }

  .viewport {
    overflow: hidden;
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
  }

  .track {
    display: flex;
    width: 300%;
    will-change: transform;
  }

  .pane,
  .month-days {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    padding: 0 0.1rem;
  }

  .pane {
    flex: 0 0 33.3333%;
    grid-template-rows: repeat(6, var(--month-row-height, 3.1rem));
  }

  .month-days {
    grid-auto-rows: var(--month-row-height, 3.1rem);
  }

  .cell {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.28rem;
    min-width: 0;
    margin: 0.06rem 0.18rem;
    border: 1px solid transparent;
    border-radius: 0.95rem;
    color: rgb(255 255 255 / 0.94);
    transition:
      background 160ms,
      border-color 160ms,
      color 160ms;
  }

  .cell:not(.dim):hover {
    background: rgb(255 255 255 / 0.05);
  }

  .cell.dim {
    cursor: default;
    color: rgb(255 255 255 / 0.34);
  }

  .num {
    position: relative;
    font-size: 1.05rem;
    line-height: 1;
  }

  .cell.today {
    border-color: rgb(255 255 255 / 0.42);
  }

  .cell.today .num {
    font-weight: 600;
  }

  .cell.today.dim {
    border-color: rgb(255 255 255 / 0.16);
  }

  .cell.selected {
    border-color: var(--nk-cyan);
    background: rgb(127 208 240 / 0.14);
  }

  .cell.selected .num {
    color: var(--nk-cyan-soft);
  }

  .cell.cursor {
    outline: 1.5px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  .note-dot {
    position: absolute;
    top: -0.32rem;
    right: -0.62rem;
    width: 0.34rem;
    height: 0.34rem;
    border-radius: 50%;
    background: #3b82f6;
    box-shadow: 0 0 5px rgb(59 130 246 / 0.7);
  }

  .dot {
    display: block;
    border-radius: 50%;
    background: var(--mark-core);
  }

  .dot.small {
    width: 0.36rem;
    height: 0.36rem;
    box-shadow: 0 0 4px color-mix(in srgb, var(--mark-tint) 55%, transparent);
  }

  .dot.big {
    width: 0.78rem;
    height: 0.78rem;
    box-shadow:
      0 0 5px color-mix(in srgb, var(--mark-tint) 90%, transparent),
      0 0 14px color-mix(in srgb, var(--mark-tint) 70%, transparent),
      0 0 26px color-mix(in srgb, var(--mark-tint) 42%, transparent);
  }

  .foot {
    display: flex;
    justify-content: flex-start;
    margin-top: 0.5rem;
    padding-top: 0.6rem;
    border-top: 1px solid rgb(255 255 255 / 0.08);
  }

  .pill {
    min-height: 2.5rem;
    padding: 0 1.1rem;
    border: 1px solid rgb(255 255 255 / 0.14);
    border-radius: 999px;
    font-size: 0.85rem;
    color: var(--nk-cyan-soft);
    transition: background 150ms;
  }

  .pill:not(:disabled):hover {
    background: rgb(127 208 240 / 0.1);
  }

  .pill:disabled {
    opacity: 0.32;
    cursor: default;
  }

  @media (pointer: coarse) {
    .nav-btn {
      width: 2.75rem;
      height: 2.75rem;
    }

    .pane,
    .month-days {
      padding: 0;
    }

    .cell {
      margin: 0.06rem 0;
    }

    .pill {
      min-height: 2.75rem;
    }
  }

  .lower {
    border-top: 1px solid rgb(255 255 255 / 0.08);
    margin-top: 0.6rem;
  }

  .legend {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 0.5rem 1.6rem;
    padding: 1.3rem 0 0.5rem;
  }

  .legend-item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.82rem;
    color: rgb(255 255 255 / 0.78);
  }

  .legend-dot {
    display: block;
    border-radius: 50%;
  }

  .legend-dot.logged {
    width: 0.4rem;
    height: 0.4rem;
    background: var(--mark-core);
    box-shadow: 0 0 5px color-mix(in srgb, var(--mark-tint) 60%, transparent);
  }

  .legend-dot.high {
    width: 0.8rem;
    height: 0.8rem;
    background: var(--mark-core);
    box-shadow:
      0 0 5px color-mix(in srgb, var(--mark-tint) 90%, transparent),
      0 0 13px color-mix(in srgb, var(--mark-tint) 60%, transparent);
  }

  .legend-dot.note {
    width: 0.36rem;
    height: 0.36rem;
    background: #3b82f6;
    box-shadow: 0 0 5px rgb(59 130 246 / 0.7);
  }
</style>
