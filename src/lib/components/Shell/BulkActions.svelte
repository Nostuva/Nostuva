<script lang="ts">
  import { flushSync, tick } from "svelte";
  import { invalidateAll } from "$app/navigation";
  import { portal } from "$lib/attachments/portal";
  import AddToExistingSpaceSheet from "$lib/components/Spaces/AddToExistingSpaceSheet.svelte";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import BarConfirm from "$lib/components/MemoryCard/BarConfirm.svelte";
  import { spaceStore } from "$lib/memoryStore/spaceStore";
  import type { MemorySelection } from "$lib/runes/memorySelection.svelte";
  import { trashCopy } from "$lib/trash/copy";
  import Glyph from "./Glyph.svelte";

  let {
    selection,
    surface,
    withDone = true,
    withCount = true,
    onSelectAll,
  }: {
    selection: MemorySelection;
    surface: "row" | "dock" | "bar";
    withDone?: boolean;
    withCount?: boolean;
    onSelectAll?: () => void;
  } = $props();

  const store = spaceStore();
  let isCreating = $state(false);
  let showAddToExisting = $state(false);
  let toolbar = $state<HTMLElement>();
  let iconsOnly = $state(false);

  const memoryIds = $derived([...selection.ids]);
  const empty = $derived(selection.count === 0);

  function labelsOverflow(node: HTMLElement) {
    const last = node.lastElementChild;
    if (!last) return false;
    const padding = parseFloat(getComputedStyle(node).paddingRight);
    const limit = node.getBoundingClientRect().right - padding;
    return last.getBoundingClientRect().right > limit + 0.5;
  }

  function fit(node: HTMLElement) {
    iconsOnly = false;
    flushSync();
    iconsOnly = labelsOverflow(node);
  }

  $effect(() => {
    if (!toolbar) return;
    const node = toolbar;
    const observer = new ResizeObserver(() => fit(node));
    observer.observe(node);
    return () => observer.disconnect();
  });

  $effect(() => {
    void selection.count;
    void tick().then(() => toolbar && fit(toolbar));
  });

  async function handleCreateSpace() {
    if (!selection.count || isCreating) return;
    isCreating = true;
    try {
      await store.create(memoryIds);
      selection.clear();
    } finally {
      isCreating = false;
    }
  }

  async function handleAddedToExisting() {
    showAddToExisting = false;
    selection.clear();
    if (!store.sealed) await invalidateAll();
  }

  async function handleMoveToTrash() {
    if (!selection.count) return;
    await store.trash(memoryIds);
    selection.clear();
  }
</script>

<div class="contents" use:portal>
  <BottomSheet
    presentation="sheet"
    open={showAddToExisting}
    onClose={() => (showAddToExisting = false)}
  >
    {#if showAddToExisting}
      <AddToExistingSpaceSheet {memoryIds} onSuccess={handleAddedToExisting} />
    {/if}
  </BottomSheet>
</div>

<div
  bind:this={toolbar}
  class="bulk"
  data-surface={surface}
  data-icons-only={iconsOnly}
  role="toolbar"
  aria-label="Selected memories"
>
  {#if withCount}
    <span class="count" aria-live="polite">
      <b>{selection.count}</b>
      <span class="word"> selected</span>
    </span>
  {/if}
  {#if store.allows("newSpaceFromSelection")}
    <button
      type="button"
      class="bar-button"
      onclick={handleCreateSpace}
      disabled={empty || isCreating}
      aria-label="New space"
    >
      {#if iconsOnly}
        <Glyph name="plus" size={20} />
      {:else}
        {isCreating ? "Creating…" : "New space"}
      {/if}
    </button>
  {/if}
  <button
    type="button"
    class="bar-button"
    onclick={() => (showAddToExisting = true)}
    disabled={empty}
    aria-label={store.sealed ? "Move to space" : "Add to space"}
  >
    {#if iconsOnly}
      <Glyph name="spaces" size={20} />
    {:else}
      {store.sealed ? "Move to space" : "Add to space"}
    {/if}
  </button>
  {#if store.sealed && onSelectAll}
    <button
      type="button"
      class="bar-button"
      aria-label="Select all"
      onclick={onSelectAll}
    >
      {#if iconsOnly}<Glyph name="check" size={18} />{:else}Select all{/if}
    </button>
  {/if}
  <BarConfirm
    id="bulk-delete-{surface}"
    iconOnly
    placement={surface === "row" ? "below" : "above"}
    label="Delete selected memories"
    line={trashCopy.moveToTrash.bulkLine(selection.count)}
    confirmLabel={trashCopy.moveToTrash.confirm}
    busyLabel={trashCopy.moveToTrash.busy}
    errorText={() => trashCopy.moveToTrash.bulkError(selection.count)}
    onConfirm={handleMoveToTrash}
  >
    {#snippet trigger()}
      <Glyph name="trash" size={18} />
    {/snippet}
  </BarConfirm>
  {#if withDone}
    <button
      type="button"
      class="bar-button done"
      onclick={() => selection.clear()}
      aria-label="Done"
    >
      {#if iconsOnly}
        <Glyph name="check" size={20} />
      {:else}
        Done
      {/if}
    </button>
  {/if}
</div>

<style>
  .bulk {
    display: flex;
    width: 100%;
    height: 100%;
    align-items: center;
    gap: 2px;
    padding: 0 6px 0 12px;
  }

  .bulk > :global(*) {
    flex: none;
  }

  .count {
    padding-right: 6px;
    font-size: 14px;
    white-space: nowrap;
    color: rgb(255 255 255 / 0.65);
    font-variant-numeric: tabular-nums;
  }

  .count b {
    font-weight: 600;
    color: rgb(255 255 255 / 0.92);
  }

  .bulk :global(.bar-button) {
    display: flex;
    min-height: 44px;
    min-width: 44px;
    align-items: center;
    justify-content: center;
    padding: 0 10px;
    border-radius: 9999px;
    font-size: 14px;
    white-space: nowrap;
    color: rgb(255 255 255 / 0.75);
    transition:
      background-color 140ms,
      color 140ms;
  }

  .bulk :global(.bar-button:hover:not(:disabled)),
  .bulk :global(.bar-button:focus-visible) {
    background: rgb(255 255 255 / 0.08);
    color: white;
    outline: none;
  }

  .bulk :global(.bar-button:focus-visible) {
    outline: 2px solid var(--nk-cyan);
  }

  .bulk :global(.bar-button:disabled) {
    opacity: 0.4;
  }

  .bulk :global(.bar-icon) {
    padding: 0;
  }

  .done {
    margin-left: auto;
    color: var(--nk-cyan) !important;
  }

  .bulk[data-surface="bar"] {
    padding: 0;
    gap: 4px;
  }

  .bulk[data-surface="dock"] {
    padding-left: 14px;
  }

  .bulk[data-surface="dock"] .word {
    display: none;
  }

  .bulk[data-surface="dock"] :global(.bar-button) {
    padding: 0 8px;
    font-size: 13px;
  }
</style>
