<script lang="ts">
  import { format } from "date-fns";
  import { parseIso } from "$lib/utils/counterDays";
  import { formatDate } from "$lib/utils/formatDate";
  import { useLayer } from "$lib/runes/layers.svelte";
  import {
    confirmPastDay,
    isPastDayConfirmed,
  } from "$lib/utils/confirmedPastDays";
  import CounterDayNote from "./CounterDayNote.svelte";
  import LotusTally from "./LotusTally.svelte";

  interface Props {
    memoryId: string;
    date: string;
    todayIso: string;
    taps: number;
    note: string | null;
    textColor: string;
    glowColor: string;
    onAdjust: (date: string, delta: number) => void;
  }

  let {
    memoryId,
    date,
    todayIso,
    taps,
    note,
    textColor,
    glowColor,
    onAdjust,
  }: Props = $props();

  let askingFor = $state<"minus" | "plus" | null>(null);
  let popoverEl = $state<HTMLElement | null>(null);
  let controlsEl = $state<HTMLElement | null>(null);

  const isPast = $derived(date < todayIso);
  const parsed = $derived(parseIso(date));
  const title = $derived(formatDate(parsed, { year: "unlessCurrent" }));

  $effect(() => {
    void date;
    askingFor = null;
  });

  function press(kind: "minus" | "plus") {
    const delta = kind === "plus" ? 1 : -1;
    if (isPast && !isPastDayConfirmed(memoryId, date)) {
      askingFor = askingFor === kind ? null : kind;
      return;
    }
    onAdjust(date, delta);
  }

  function confirm() {
    if (!askingFor) return;
    const delta = askingFor === "plus" ? 1 : -1;
    confirmPastDay(memoryId, date);
    askingFor = null;
    onAdjust(date, delta);
  }

  function handlePointerDown(e: PointerEvent) {
    if (!askingFor || !(e.target instanceof Node)) return;
    if (popoverEl?.contains(e.target) || controlsEl?.contains(e.target)) return;
    askingFor = null;
  }

  useLayer(
    "menu",
    () => askingFor !== null,
    () => (askingFor = null),
  );
</script>

<svelte:window onpointerdown={handlePointerDown} />

<section
  class="day-panel"
  style="--text: {textColor}; --glow: {glowColor};"
  aria-label="Details for {title}"
>
  <header class="day-head">
    <h2 class="day-title">
      {title}
    </h2>
    <p class="day-weekday">{format(parsed, "EEEE")}</p>
  </header>

  <p class="section-label">Logged</p>
  <div class="logged-row">
    <div class="tally">
      {#if taps > 0}
        <LotusTally
          count={taps}
          {textColor}
          {glowColor}
          size="sm"
          align="start"
          when="logged"
        />
      {/if}
    </div>
    <p class="times tabular-nums">× {taps} {taps === 1 ? "time" : "times"}</p>
    <div bind:this={controlsEl} class="controls">
      <button
        type="button"
        class="step"
        disabled={taps === 0}
        aria-label="Remove one tap"
        onclick={() => press("minus")}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 12h12" /></svg>
      </button>
      <button
        type="button"
        class="step plus"
        aria-label="Add one tap"
        onclick={() => press("plus")}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 5.5v13M5.5 12h13" />
        </svg>
      </button>

      {#if askingFor}
        <div
          bind:this={popoverEl}
          class="popover"
          class:from-plus={askingFor === "plus"}
          role="alertdialog"
          aria-label="Confirm change to a past day"
        >
          <p class="pop-title">Are you sure?</p>
          <p class="pop-text">Just making sure.</p>
          <div class="pop-actions">
            <button type="button" class="pop-btn yes" onclick={confirm}>
              Yes
            </button>
            <button
              type="button"
              class="pop-btn"
              onclick={() => (askingFor = null)}
            >
              Nope
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>

  <p class="section-label">Note</p>
  <CounterDayNote
    {memoryId}
    {date}
    {note}
    {textColor}
    {glowColor}
    variant="sheet"
    placeholder="add a note for this day…"
  />
</section>

<style>
  .day-panel {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 1rem 0.35rem 0.5rem;
  }

  .day-head {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }

  .day-title {
    font-family: var(--font-sans);
    font-size: 1.55rem;
    font-weight: 500;
    line-height: 1.15;
    color: rgba(255, 255, 255, 0.96);
  }

  .day-weekday {
    font-size: 1rem;
    color: rgba(255, 255, 255, 0.62);
  }

  .section-label {
    margin-top: 0.4rem;
    font-size: 0.72rem;
    letter-spacing: 0.3em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.62);
  }

  .logged-row {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    min-height: 3rem;
  }

  .tally {
    flex: 1 1 0;
    min-width: 0;
  }

  .times {
    flex-shrink: 0;
    font-size: 1.02rem;
    color: rgba(255, 255, 255, 0.9);
    white-space: nowrap;
  }

  .controls {
    position: relative;
    display: flex;
    flex-shrink: 0;
    gap: 0.8rem;
  }

  .step {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.28);
    color: rgba(255, 255, 255, 0.92);
    transition:
      transform 120ms cubic-bezier(0.16, 1, 0.3, 1),
      background 150ms,
      border-color 150ms;
    touch-action: manipulation;
  }

  .step svg {
    width: 1.35rem;
    height: 1.35rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
  }

  .step:not(:disabled):hover {
    background: rgba(255, 255, 255, 0.07);
  }

  .step:not(:disabled):active {
    transform: scale(0.92);
  }

  .step:disabled {
    opacity: 0.32;
  }

  .step.plus {
    border-color: color-mix(in srgb, var(--glow) 75%, transparent);
    color: color-mix(in srgb, var(--glow) 60%, #ffe2ae);
    box-shadow: 0 0 10px color-mix(in srgb, var(--glow) 22%, transparent);
  }

  .step:focus-visible {
    outline: 1.5px solid color-mix(in srgb, var(--glow) 80%, #fff);
    outline-offset: 2px;
  }

  .popover {
    --tail-x: 4.98rem;
    position: absolute;
    right: -0.35rem;
    bottom: calc(100% + 0.8rem);
    z-index: 5;
    width: 10.25rem;
    padding: 0.85rem 0.8rem 0.8rem;
    border-radius: 1.1rem;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgb(22 22 24 / 0.98);
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.6);
    text-align: center;
    animation: pop-in 200ms cubic-bezier(0.16, 1, 0.3, 1) both;
    transform-origin: var(--tail-x) 100%;
  }

  .popover.from-plus {
    --tail-x: 8.53rem;
  }

  .popover::after {
    content: "";
    position: absolute;
    left: calc(var(--tail-x) - 0.45rem);
    bottom: -0.45rem;
    width: 0.9rem;
    height: 0.9rem;
    border-right: 1px solid rgba(255, 255, 255, 0.12);
    border-bottom: 1px solid rgba(255, 255, 255, 0.12);
    background: rgb(22 22 24 / 0.98);
    transform: rotate(45deg);
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.88) translateY(6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .pop-title {
    font-size: 0.98rem;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.96);
  }

  .pop-text {
    margin-top: 0.15rem;
    font-size: 0.8rem;
    color: rgba(255, 255, 255, 0.6);
  }

  .pop-actions {
    display: flex;
    gap: 0.45rem;
    margin-top: 0.7rem;
  }

  .pop-btn {
    flex: 1;
    padding: 0.5rem 0;
    border-radius: 0.65rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(255, 255, 255, 0.04);
    font-size: 0.9rem;
    color: rgba(255, 255, 255, 0.72);
    transition: background 150ms;
  }

  .pop-btn:hover {
    background: rgba(255, 255, 255, 0.1);
  }

  .pop-btn.yes {
    color: #ff7358;
  }

  @media (prefers-reduced-motion: reduce) {
    .popover {
      animation: none;
    }
  }
</style>
