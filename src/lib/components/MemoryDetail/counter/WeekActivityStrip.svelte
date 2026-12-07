<script lang="ts">
  import type { CounterEntry } from "$lib/types/counters";
  import {
    HIGH_ACTIVITY_TAPS,
    lastDaysEnding,
    parseIso,
  } from "$lib/utils/counterDays";

  interface Props {
    counterEntries: CounterEntry[];
    daysWithTaps: number;
    todayIso: string;
    startDate: string;
    textColor: string;
    glowColor: string;
    onSelectDay?: (iso: string) => void;
  }

  let {
    counterEntries,
    daysWithTaps,
    todayIso,
    startDate,
    textColor,
    glowColor,
    onSelectDay,
  }: Props = $props();

  interface WeekDay {
    iso: string;
    label: string;
    longLabel: string;
    taps: number;
    beforeStart: boolean;
  }

  const days = $derived.by<WeekDay[]>(() => {
    const taps = new Map(
      counterEntries.map(entry => [entry.entry_date, entry.increment_count]),
    );
    return lastDaysEnding(todayIso, 7).map(iso => {
      const date = parseIso(iso);
      return {
        iso,
        label: date
          .toLocaleDateString(undefined, { weekday: "short" })
          .toUpperCase(),
        longLabel: date.toLocaleDateString(undefined, {
          weekday: "long",
          month: "long",
          day: "numeric",
        }),
        taps: taps.get(iso) ?? 0,
        beforeStart: iso < startDate,
      };
    });
  });
</script>

<div
  class="week-strip"
  data-pond-keepout
  style="--text: {textColor}; --glow: {glowColor};"
  role="group"
  aria-label="Last 7 days activity"
>
  <div class="days">
    {#each days as day (day.iso)}
      <button
        type="button"
        class="day hit-44"
        class:today={day.iso === todayIso}
        class:before-start={day.beforeStart}
        disabled={day.beforeStart}
        aria-label={day.beforeStart
          ? `${day.longLabel}, before the start`
          : `${day.longLabel}, ${day.taps} ${day.taps === 1 ? "tap" : "taps"}`}
        onclick={() => onSelectDay?.(day.iso)}
      >
        <span class="lbl">{day.label}</span>
        <span
          class="circle"
          class:active={day.taps > 0}
          class:lotus-day={day.taps >= HIGH_ACTIVITY_TAPS}
        ></span>
      </button>
    {/each}
  </div>

  <div class="total">
    <span class="total-lbl">Days</span>
    <span class="total-value tabular-nums">{daysWithTaps}</span>
  </div>
</div>

<style>
  .week-strip {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.25rem clamp(0.5rem, 3vw, 1.1rem);
    padding: 0 0.25rem;
    max-width: 100%;
  }

  .days {
    display: flex;
    gap: 0;
  }

  .day {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.7rem;
    min-width: 2.75rem;
    padding: 0.35rem 0.1rem 0.5rem;
    border-radius: 0.75rem;
    transition: background 150ms;
  }

  .day:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.04);
  }

  .day:focus-visible {
    outline: 1.5px solid color-mix(in srgb, var(--glow) 70%, transparent);
    outline-offset: 1px;
  }

  .day:disabled {
    cursor: default;
  }

  .day.before-start .lbl {
    color: var(--nk-before-start);
  }

  .day.before-start .circle {
    border-color: var(--nk-before-start);
    border-style: dashed;
  }

  .lbl {
    font-size: 0.64rem;
    font-weight: 500;
    letter-spacing: 0.16em;
    color: rgba(255, 255, 255, 0.72);
  }

  .today .lbl {
    color: rgba(255, 255, 255, 0.95);
  }

  .circle {
    width: 0.8rem;
    height: 0.8rem;
    border-radius: 50%;
    border: 1.2px solid rgba(160, 190, 225, 0.55);
    transition:
      background 200ms,
      box-shadow 200ms,
      border-color 200ms;
  }

  .circle.active {
    border-color: transparent;
    background: radial-gradient(
      circle at 50% 45%,
      #fff3d6 0%,
      color-mix(in srgb, var(--glow) 55%, #fff3d6) 50%,
      var(--text) 100%
    );
    box-shadow:
      0 0 4px color-mix(in srgb, var(--glow) 95%, transparent),
      0 0 11px color-mix(in srgb, var(--glow) 70%, transparent),
      0 0 22px color-mix(in srgb, var(--glow) 38%, transparent);
  }

  .circle.lotus-day {
    box-shadow:
      0 0 5px color-mix(in srgb, var(--glow) 100%, transparent),
      0 0 14px color-mix(in srgb, var(--glow) 80%, transparent),
      0 0 30px color-mix(in srgb, var(--glow) 50%, transparent);
  }

  .total {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.2rem;
    padding-bottom: 0.35rem;
    padding-left: 0.35rem;
  }

  .total-lbl {
    font-size: 0.64rem;
    font-weight: 500;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--text) 85%, transparent);
  }

  .total-value {
    font-family: var(--font-serif);
    font-size: 1.7rem;
    line-height: 1;
    color: var(--text);
    text-shadow: 0 0 12px color-mix(in srgb, var(--glow) 45%, transparent);
  }
</style>
