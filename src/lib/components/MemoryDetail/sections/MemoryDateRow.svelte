<script lang="ts">
  import { error } from "@tauri-apps/plugin-log";
  import DatePicker from "$lib/components/DatePicker.svelte";
  import { memoryStore } from "$lib/memoryStore";
  import { notice } from "$lib/runes/activity.svelte";
  import type { Memory } from "$lib/types/memories";
  import {
    dateSourceNote,
    localIsoDate,
    memoryDate,
    detailDateTime,
    moveToLocalDay,
  } from "./infoMetadata";

  let { memory, label }: { memory: Memory; label: string } = $props();

  const store = memoryStore();
  let open = $state(false);
  let saving = $state(false);
  let trigger = $state<HTMLButtonElement | null>(null);

  const sourceNote = $derived(
    memory.date_source === "capture"
      ? "From the file"
      : dateSourceNote(memory.date_source),
  );
  const isHand = $derived(memory.date_source === "hand");

  async function save(ms: number | null) {
    if (saving) return;
    saving = true;
    try {
      await store.setDate(memory.id, ms);
    } catch (e) {
      error(`Failed to set the date of [${memory.id}]: ${String(e)}`);
      notice.error("Couldn't change the date");
    } finally {
      saving = false;
    }
  }

  async function resetToSavedDate() {
    await save(null);
    trigger?.focus();
  }

  function choose(iso: string) {
    const current = memoryDate(memory);
    if (iso === localIsoDate(current)) return;
    void save(moveToLocalDay(current, iso));
  }
</script>

<div class="detail-row date-row">
  <button
    bind:this={trigger}
    type="button"
    aria-busy={saving}
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <span>{label}</span>
    <span class="value-control">
      <span class="value" data-copy="date"
        >{detailDateTime(memoryDate(memory))}</span
      >
      <small class="detail-note">{sourceNote}</small>
    </span>
  </button>
  {#if isHand}
    <button
      type="button"
      class="reset detail-link"
      disabled={saving}
      onclick={resetToSavedDate}>Use saved date</button
    >
  {/if}
</div>

<DatePicker
  {open}
  title={label}
  value={localIsoDate(memoryDate(memory))}
  anchor={trigger}
  onSelect={choose}
  onClose={() => (open = false)}
/>

<style>
  .date-row {
    flex-wrap: wrap;
    gap: 0;
  }
  .date-row > button:first-child {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    min-height: 2.75rem;
    color: rgb(255 255 255 / 0.5);
    text-align: left;
    cursor: pointer;
  }
  .value-control {
    padding-block: 0.25rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .value-control small {
    display: block;
  }
  .value {
    color: rgb(255 255 255 / 0.9);
  }
  .reset {
    margin-left: auto;
  }
</style>
