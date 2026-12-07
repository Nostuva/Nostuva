<script lang="ts">
  import { tick } from "svelte";
  import { slide } from "svelte/transition";
  import DatePicker from "$lib/components/DatePicker.svelte";
  import { motion } from "$lib/motion/prefs.svelte";
  import { formatDay } from "$lib/utils/counterDays";
  import InlineCalendar from "./InlineCalendar.svelte";
  import {
    startBounds,
    startLabel,
    targetBounds,
    type CounterDraft,
    type DateBounds,
    type DateFieldName,
  } from "./model";

  interface Props {
    draft: CounterDraft;
    todayIso: string;
    inline: boolean;
    open: DateFieldName | null;
    onstart: (iso: string) => void;
    ontarget: (iso: string) => void;
  }

  interface Row {
    field: DateFieldName;
    label: string;
    value: string;
    bounds: DateBounds;
    choose: (iso: string) => void;
  }

  const SLIDE_MS = 220;

  let {
    draft,
    todayIso,
    inline,
    open = $bindable(),
    onstart,
    ontarget,
  }: Props = $props();

  let calendars = $state<Partial<Record<DateFieldName, InlineCalendar>>>({});

  const rows = $derived.by<Row[]>(() => {
    const start: Row = {
      field: "start",
      label: startLabel(draft.kind),
      value: draft.startDate,
      bounds: startBounds(draft, todayIso),
      choose: onstart,
    };
    if (draft.kind !== "decrease") return [start];
    const target: Row = {
      field: "target",
      label: "Target date",
      value: draft.targetDate,
      bounds: targetBounds(draft),
      choose: ontarget,
    };
    return [target, start];
  });

  function toggle(field: DateFieldName, byKeyboard: boolean) {
    open = open === field ? null : field;
    if (open === field && inline && byKeyboard) focusCalendar(field);
  }

  async function focusCalendar(field: DateFieldName) {
    await tick();
    calendars[field]?.focus();
  }

  function stepIntoCalendar(event: KeyboardEvent, field: DateFieldName) {
    if (event.key !== "ArrowDown" || !inline || open !== field) return;
    event.preventDefault();
    calendars[field]?.focus();
  }

  function pick(row: Row, iso: string) {
    row.choose(iso);
    document
      .querySelector<HTMLElement>(`[data-date-row="${row.field}"] .row`)
      ?.focus({ preventScroll: true });
    open = null;
  }

  function duration() {
    return motion.reduced ? 0 : SLIDE_MS;
  }
</script>

<div class="rows">
  {#each rows as row (row.field)}
    {@const expanded = open === row.field}
    <div class="date" data-date-row={row.field}>
      <button
        type="button"
        class="row"
        aria-expanded={expanded}
        aria-haspopup={inline ? undefined : "dialog"}
        onclick={event => toggle(row.field, event.detail === 0)}
        onkeydown={event => stepIntoCalendar(event, row.field)}
      >
        <span class="label">{row.label}</span>
        <span class="value" class:empty={!row.value}>
          {row.value ? formatDay(row.value, todayIso) : "Pick a day"}
        </span>
        <svg class="chevron" viewBox="0 0 16 16" aria-hidden="true">
          <path d="M6 3.5 10.5 8 6 12.5" />
        </svg>
      </button>

      {#if inline && expanded}
        <div transition:slide={{ duration: duration() }}>
          <InlineCalendar
            bind:this={calendars[row.field]}
            todayShortcut={row.field === "start"}
            label={row.label}
            value={row.value}
            bounds={row.bounds}
            {todayIso}
            onselect={iso => pick(row, iso)}
          />
        </div>
      {:else if !inline}
        <DatePicker
          sheetOnly
          open={expanded}
          title={row.label}
          value={row.value || null}
          min={row.bounds.min}
          max={row.bounds.max}
          onSelect={row.choose}
          onClose={() => (open = null)}
        />
      {/if}
    </div>
  {/each}
</div>

<style>
  .rows {
    border-top: 1px solid var(--places-edge, rgb(150 190 220 / 0.1));
  }

  .date {
    border-bottom: 1px solid var(--places-edge, rgb(150 190 220 / 0.1));
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: calc(100% + 1rem);
    min-height: 3.25rem;
    margin-inline: -0.5rem;
    padding: 0 0.5rem;
    font-size: 0.875rem;
    text-align: left;
    cursor: pointer;
  }

  .row:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
    border-radius: var(--nk-radius-inner);
  }

  .label {
    flex: 1;
    color: rgb(255 255 255 / 0.62);
  }

  .value {
    color: rgb(255 255 255 / 0.9);
  }

  .value.empty {
    color: var(--nk-cyan);
  }

  .chevron {
    width: 1rem;
    height: 1rem;
    fill: none;
    stroke: rgb(255 255 255 / 0.5);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 180ms;
  }

  .row[aria-expanded="true"] .chevron {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
