<script lang="ts">
  import { onMount } from "svelte";
  import MonthCalendar from "$lib/components/MonthCalendar.svelte";
  import type { DateBounds } from "./model";

  interface Props {
    label: string;
    value: string;
    bounds: DateBounds;
    todayIso: string;
    todayShortcut: boolean;
    onselect: (iso: string) => void;
  }

  let { label, value, bounds, todayIso, todayShortcut, onselect }: Props =
    $props();

  let group = $state<HTMLElement>();
  let keysOn = $state(true);

  onMount(() => {
    keysOn = false;
  });

  export function focus() {
    group?.focus({ preventScroll: true });
  }

  function leaveKeys(event: FocusEvent) {
    if (!group?.contains(event.relatedTarget as Node | null)) keysOn = false;
  }
</script>

<div
  bind:this={group}
  class="calendar"
  role="group"
  aria-label={label}
  tabindex="-1"
  onfocusin={() => (keysOn = true)}
  onfocusout={leaveKeys}
>
  <MonthCalendar
    active={keysOn}
    value={value || null}
    min={bounds.min}
    max={bounds.max}
    {todayIso}
    accepts={todayShortcut ? undefined : () => true}
    onSelect={onselect}
  />
</div>

<style>
  .calendar {
    --month-row-height: 2.25rem;
    padding: 0.25rem 0 0.5rem;
    outline: none;
  }

  .calendar:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
    border-radius: var(--nk-radius-inner);
  }
</style>
