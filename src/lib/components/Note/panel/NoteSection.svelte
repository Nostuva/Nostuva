<script lang="ts">
  import { goto } from "$app/navigation";
  import type { Editor } from "@tiptap/core";
  import { error } from "@tauri-apps/plugin-log";
  import DatePicker from "$lib/components/DatePicker.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import SpacesSection from "$lib/components/Spaces/SpacesSection.svelte";
  import CloudDescription from "$lib/components/MemoryDetail/sections/CloudDescription.svelte";
  import ProtectedPlacement from "$lib/components/Protected/ProtectedPlacement.svelte";
  import { bookmark, clockRepeat, trash } from "$icons";
  import { memoryStore } from "$lib/memoryStore";
  import { trashCopy } from "$lib/trash/copy";
  import { taskSelection } from "$runes";
  import { notice } from "$lib/runes/activity.svelte";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import {
    dateSourceNote,
    localIsoDate,
    memoryDate,
    memoryDateLabel,
    moveToLocalDay,
  } from "$lib/components/MemoryDetail/sections/infoMetadata";
  import type { Memory } from "$lib/types/memories";
  import type { TodoMeta } from "$lib/db/todos";
  import type { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";
  import { noteChrome } from "../noteChrome.svelte";
  import { noteHasTasks } from "./panelState";

  interface Props {
    memory: Memory;
    todoMeta: TodoMeta | null;
    persistence?: MemoryPersistenceController;
    editor: Editor | null;
    isPinned: boolean;
    isPinning: boolean;
    onTogglePin: () => void;
  }

  const DATE_PICKER_DELAY_MS = 260;

  let {
    memory,
    todoMeta,
    persistence,
    editor,
    isPinned,
    isPinning,
    onTogglePin,
  }: Props = $props();

  const store = memoryStore();
  let datePickerOpen = $state(false);
  let dateSaving = $state(false);
  let dateTrigger = $state<HTMLButtonElement | null>(null);
  let confirmingDelete = $state(false);
  let deleting = $state(false);
  let deleteError = $state("");
  let editorHasTasks = $state(false);

  const isHandDate = $derived(memory.date_source === "hand");
  const hasTasks = $derived(
    editor ? editorHasTasks : !!memory.body?.includes('"taskItem"'),
  );
  const lastReset = $derived(todoMeta?.last_reset_at ?? null);

  async function saveDate(ms: number | null) {
    if (dateSaving) return;
    dateSaving = true;
    try {
      await store.setDate(memory.id, ms);
    } catch (e) {
      error(`Failed to set the date of [${memory.id}]: ${String(e)}`);
      notice.error("Couldn't change the date. Try again.");
    } finally {
      dateSaving = false;
    }
  }

  function chooseDate(iso: string) {
    const current = memoryDate(memory);
    if (iso === localIsoDate(current)) return;
    void saveDate(moveToLocalDay(current, iso));
  }

  async function useSavedDate() {
    await saveDate(null);
    dateTrigger?.focus();
  }

  async function deleteNote() {
    if (deleting) return;
    deleting = true;
    deleteError = "";
    try {
      await persistence?.flushNow();
      persistence?.discardPendingChanges();
      await store.trash(memory.id);
      noteChrome.closePanel({ keyboard: false });
      await goto(store.home);
    } catch (e) {
      deleteError = trashCopy.moveToTrash.bulkError(1);
      error(`Failed to delete memory [${memory.id}]: ${String(e)}`);
      deleting = false;
    }
  }

  function cancelDelete() {
    confirmingDelete = false;
    deleteError = "";
  }

  function openRepeat() {
    taskSelection.openConfig(memory.id, "memory");
  }

  function datePickerDelay() {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches
      ? 0
      : DATE_PICKER_DELAY_MS;
  }

  function toggleDatePicker() {
    if (!datePickerOpen) dateTrigger?.focus({ preventScroll: true });
    datePickerOpen = !datePickerOpen;
  }

  $effect(() => {
    const request = noteChrome.spotRequest;
    if (request?.spot !== "date") return;
    const timer = setTimeout(() => {
      dateTrigger?.focus({ preventScroll: true });
      datePickerOpen = true;
    }, datePickerDelay());
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const tracked = editor;
    if (!tracked) return;
    const refreshTasks = () => {
      editorHasTasks = noteHasTasks(tracked);
    };
    refreshTasks();
    tracked.on("update", refreshTasks);
    return () => tracked.off("update", refreshTasks);
  });
</script>

<div class="note-section">
  {#if persistence?.lastError}
    <p class="save-failed" role="alert">
      Couldn't save your changes.
      <button
        type="button"
        class="link"
        data-panel-action="retry-save"
        onclick={() => persistence?.flushNow()}>Try again</button
      >
    </p>
  {/if}

  <div class="block" data-panel-spot="date">
    <button
      bind:this={dateTrigger}
      type="button"
      class="row-button"
      data-panel-action="date"
      aria-busy={dateSaving}
      aria-haspopup="dialog"
      aria-expanded={datePickerOpen}
      onmousedown={event => event.preventDefault()}
      onclick={toggleDatePicker}
    >
      <span class="row-label">Date</span>
      <span class="row-value date"
        >{memoryDateLabel(memory)}<span class="chevron" aria-hidden="true"
          >›</span
        ></span
      >
    </button>
    <p class="note">
      <span>{dateSourceNote(memory.date_source)}</span>
      {#if isHandDate}
        <button
          type="button"
          class="link"
          data-panel-action="date-reset"
          disabled={dateSaving}
          onclick={useSavedDate}>Use saved date</button
        >
      {/if}
    </p>
  </div>

  <div class="block">
    <button
      type="button"
      class="row-button"
      class:pinned={isPinned}
      data-panel-action="pin"
      role="switch"
      aria-checked={isPinned}
      aria-label="Pin note"
      disabled={isPinning}
      onmousedown={event => event.preventDefault()}
      onclick={onTogglePin}
    >
      <span class="row-label with-icon"
        ><Icon icon={bookmark} class="size-4" />{isPinned
          ? "Pinned"
          : "Pin"}</span
      >
    </button>
  </div>

  {#if store.allows("analysis")}
    {#key memory.id}
      <CloudDescription memoryId={memory.id} />
    {/key}
  {/if}

  {#if hasTasks && store.allows("reminders")}
    <div class="block">
      <button
        type="button"
        class="row-button"
        data-panel-action="repeat"
        onmousedown={event => event.preventDefault()}
        onclick={openRepeat}
      >
        <span class="row-label with-icon"
          ><Icon icon={clockRepeat} class="size-4" />Repeat and reminders</span
        >
        <span class="row-value"
          ><span class="chevron" aria-hidden="true">›</span></span
        >
      </button>
      {#if lastReset}
        <p class="note">
          <span
            >Last reset <span class="time"
              >{formatDateTime(lastReset, { year: "always" })}</span
            ></span
          >
        </p>
      {/if}
    </div>
  {/if}

  <div class="block" data-panel-spot="spaces">
    {#if store.allows("spaces")}
      <SpacesSection
        memoryId={memory.id}
        variant="panel"
        onChange={() => noteChrome.spacesChanged()}
      />
    {:else}
      <ProtectedPlacement
        memoryId={memory.id}
        beforeMove={async () => {
          await persistence?.flushNow();
          if (persistence?.isDirty) throw new Error("unsaved changes");
        }}
      />
    {/if}
  </div>

  <div class="block">
    {#if deleteError}<p class="delete-error" role="alert">{deleteError}</p>{/if}
    {#if confirmingDelete}
      <p class="confirm-line">{trashCopy.moveToTrash.noteLine}</p>
      <div class="confirm-actions">
        <button
          type="button"
          class="row-button inline"
          data-panel-action="delete-cancel"
          disabled={deleting}
          onmousedown={event => event.preventDefault()}
          onclick={cancelDelete}>Cancel</button
        >
        <button
          type="button"
          class="row-button danger inline"
          data-panel-action="delete-confirm"
          disabled={deleting}
          onmousedown={event => event.preventDefault()}
          onclick={deleteNote}
        >
          <Icon icon={trash} class="size-4" />{deleting
            ? trashCopy.moveToTrash.busy
            : trashCopy.moveToTrash.confirm}
        </button>
      </div>
    {:else}
      <button
        type="button"
        class="row-button danger"
        data-panel-action="delete"
        disabled={deleting}
        onmousedown={event => event.preventDefault()}
        onclick={() => (confirmingDelete = true)}
      >
        <span class="row-label with-icon"
          ><Icon icon={trash} class="size-4" />Delete note</span
        >
      </button>
    {/if}
  </div>
</div>

<DatePicker
  open={datePickerOpen}
  title="Date"
  value={localIsoDate(memoryDate(memory))}
  anchor={dateTrigger}
  onSelect={chooseDate}
  onClose={() => (datePickerOpen = false)}
/>

<style>
  .note-section {
    display: flex;
    flex-direction: column;
    padding-bottom: 8px;
  }

  .block {
    padding-block: 6px;
  }

  .block + .block {
    margin-top: 6px;
    border-top: 1px solid rgb(255 255 255 / 0.07);
  }

  .row-button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: var(--panel-control, 36px);
    padding-inline: 2px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.86);
    font-size: 0.9375rem;
    text-align: left;
    -webkit-tap-highlight-color: transparent;
    transition:
      background-color 150ms ease,
      color 150ms ease;
  }

  .row-button.inline {
    width: auto;
    padding-inline: 12px;
  }

  .row-button.danger {
    color: #f87171;
  }

  .row-button.pinned {
    color: var(--nk-amber);
  }

  @media (hover: hover) {
    .row-button:hover:not(:disabled) {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .row-button:active:not(:disabled) {
    background: rgb(255 255 255 / 0.1);
  }

  .row-button:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .row-button:disabled,
  .link:disabled {
    opacity: 0.5;
  }

  .row-label {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .row-value {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: rgb(255 255 255 / 0.62);
    font-variant-numeric: tabular-nums;
  }

  .row-value.date,
  .time {
    color: var(--nk-amber);
  }

  .chevron {
    color: rgb(255 255 255 / 0.5);
    font-size: 1.25rem;
    line-height: 1;
  }

  .note,
  .confirm-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 0;
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    line-height: 1.5;
  }

  .confirm-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .link {
    min-height: var(--panel-control, 36px);
    padding-inline: 4px;
    border-radius: 9px;
    color: var(--nk-cyan-soft);
    font: inherit;
    -webkit-tap-highlight-color: transparent;
  }

  .save-failed,
  .delete-error {
    margin: 0 0 6px;
    padding-inline: 2px;
    color: #fca5a5;
    font-size: 0.8125rem;
  }

  @media (prefers-reduced-motion: reduce) {
    .row-button {
      transition: none;
    }
  }
</style>
