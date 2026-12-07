<script lang="ts">
  import DatePicker from "$lib/components/DatePicker.svelte";
  import { localDateString } from "$lib/db/counters";
  import { formatDay } from "$lib/utils/counterDays";

  interface Props {
    label: string;
    value?: string;
    monthdays?: number[];
    emptyLabel?: string;
    min?: string | null;
    max?: string | null;
    markToday?: boolean;
    disabled?: boolean;
    onSelect?: (iso: string) => void;
    onToggleMonthday?: (day: number) => void;
  }

  let {
    label,
    value = "",
    monthdays,
    emptyLabel = "Pick a day",
    min = null,
    max = null,
    markToday = false,
    disabled = false,
    onSelect,
    onToggleMonthday,
  }: Props = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement | null>(null);

  const todayIso = $derived(localDateString(new Date()));
  const isToday = $derived(value === todayIso);
  const display = $derived(
    monthdays === undefined
      ? value
        ? formatDay(value, todayIso)
        : ""
      : [...monthdays].sort((a, b) => a - b).join(", "),
  );
</script>

<button
  bind:this={trigger}
  type="button"
  class="date-field"
  {disabled}
  aria-haspopup="dialog"
  aria-expanded={open}
  onclick={() => (open = !open)}
>
  <span class="label">{label}</span>
  <span class="value-control">
    <span class="value" class:empty={!display}>{display || emptyLabel}</span>
    {#if markToday && isToday}
      <span class="default-hint">default</span>
    {/if}
    <span class="chevron" aria-hidden="true">›</span>
  </span>
</button>

<DatePicker
  {open}
  title={label}
  value={value || null}
  {monthdays}
  {min}
  {max}
  anchor={trigger}
  {onSelect}
  {onToggleMonthday}
  onClose={() => (open = false)}
/>

<style>
  .date-field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    width: 100%;
    min-height: 3rem;
    padding: 0.5rem 1rem;
    border: 1px solid rgb(255 255 255 / 0.08);
    border-radius: 0.75rem;
    background: rgb(255 255 255 / 0.04);
    font-size: 0.875rem;
    text-align: left;
    transition:
      border-color 150ms,
      background 150ms;
  }

  .date-field:not(:disabled):hover {
    border-color: rgb(255 255 255 / 0.16);
  }

  .date-field:focus-visible,
  .date-field[aria-expanded="true"] {
    outline: none;
    border-color: rgb(255 255 255 / 0.28);
  }

  .date-field:disabled {
    cursor: wait;
    opacity: 0.5;
  }

  .label {
    color: rgb(255 255 255 / 0.62);
  }

  .value-control {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .value {
    color: rgb(255 255 255 / 0.9);
  }

  .value.empty {
    color: rgb(255 255 255 / 0.5);
  }

  .default-hint {
    font-size: 0.6875rem;
    letter-spacing: 0.06em;
    color: rgb(255 255 255 / 0.5);
  }

  .chevron {
    font-size: 1.25rem;
    line-height: 1;
    color: rgb(255 255 255 / 0.5);
  }
</style>
