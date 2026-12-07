<script lang="ts" module>
  import type { Memory } from "$types";

  export type QuickMenuContext = {
    memory: Memory;
    close: () => void;
    select: () => void;
  };
</script>

<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import { error } from "@tauri-apps/plugin-log";
  import { spaceStore } from "$lib/memoryStore/spaceStore";
  import AddToExistingSpaceSheet from "$lib/components/Spaces/AddToExistingSpaceSheet.svelte";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import TrashConfirmSheet from "$lib/components/Trash/TrashConfirmSheet.svelte";
  import { trashCopy } from "$lib/trash/copy";
  import type { Space } from "$lib/types";
  import { bookmark, check, close as closeIcon, lock, trash } from "$icons";
  import { notice } from "$lib/runes/activity.svelte";
  import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import QuickMenuItem from "./QuickMenuItem.svelte";
  import {
    menuItems,
    menuKeydown,
    placeMenu,
    watchDismiss,
  } from "$lib/contextMenu/shell";

  let {
    grid,
    space,
    items = dashboardItems,
  }: {
    grid: MemoryGrid;
    space?: Space;
    items?: Snippet<[QuickMenuContext]>;
  } = $props();

  const store = spaceStore();
  let moveId = $state<string>();
  let trashId = $state<string>();

  function ask(action: "move" | "trash") {
    if (!menu) return;
    if (action === "move") moveId = menu.memory.id;
    else trashId = menu.memory.id;
    close();
  }

  let menuEl = $state<HTMLElement | null>(null);
  let width = $state(0);
  let height = $state(0);

  const menu = $derived(grid.menu);
  const pinned = $derived(!!menu?.memory.is_pinned);

  const position = $derived(
    menu ? placeMenu(menu, width, height) : { left: 0, top: 0 },
  );

  function close(restoreFocus = false) {
    const opener = grid.menu?.opener;
    const origin = grid.menu?.origin;
    grid.closeMenu();
    if (restoreFocus && origin === "keyboard") opener?.focus();
  }

  async function togglePin() {
    if (!menu) return;
    const { memory } = menu;
    const nextPinned = !memory.is_pinned;
    close();
    try {
      await store.pin(memory.id, nextPinned);
    } catch (e) {
      if (!store.sealed)
        void error(`Failed to toggle pin for [${memory.id}]: ${String(e)}`);
      notice.error("Couldn't update the pin");
    }
  }

  async function remove() {
    if (!menu || !space) return;
    const memoryId = menu.memory.id;
    close();
    try {
      await store.remove(space, memoryId);
    } catch (failure) {
      notice.error("Couldn't remove the memory", String(failure));
    }
  }

  function startSelecting() {
    if (!menu) return;
    grid.selection.begin(menu.memory.id);
    close();
  }

  useLayer(
    "quickMenu",
    () => !!menu,
    () => close(true),
  );

  $effect(() => {
    if (!menu) return;
    const stop = watchDismiss(
      () => menuEl,
      () => close(),
    );
    void tick().then(() => menuItems(menuEl)[0]?.focus());
    return stop;
  });
</script>

{#snippet dashboardItems()}
  <QuickMenuItem
    icon={bookmark}
    label={pinned ? "Unpin" : "Pin"}
    onclick={togglePin}
  />
  <QuickMenuItem icon={check} label="Select" onclick={startSelecting} />
  {#if space && store.allows("removeSpaceMembership")}<QuickMenuItem
      icon={closeIcon}
      label="Remove from space"
      onclick={remove}
    />{/if}
  {#if store.sealed}
    <QuickMenuItem
      icon={lock}
      label="Move to space"
      onclick={() => ask("move")}
    />
    <QuickMenuItem
      icon={trash}
      label="Move to Trash"
      danger
      onclick={() => ask("trash")}
    />
  {/if}
{/snippet}

{#if menu}
  <div
    bind:this={menuEl}
    bind:offsetWidth={width}
    bind:offsetHeight={height}
    role="menu"
    tabindex="-1"
    aria-label="Memory actions"
    onkeydown={event => menuKeydown(event, menuEl, close)}
    class="quick-menu"
    style:left="{position.left}px"
    style:top="{position.top}px"
    style:visibility={width === 0 ? "hidden" : "visible"}
  >
    {@render items({ memory: menu.memory, close, select: startSelecting })}
  </div>
{/if}

{#if moveId}
  <BottomSheet presentation="sheet" open onClose={() => (moveId = undefined)}>
    <AddToExistingSpaceSheet
      memoryIds={[moveId]}
      onSuccess={() => (moveId = undefined)}
    />
  </BottomSheet>
{/if}

{#if trashId}
  <TrashConfirmSheet
    open
    question={trashCopy.moveToTrash.sheetQuestion(1)}
    line={trashCopy.moveToTrash.sheetLine(1)}
    confirmLabel={trashCopy.moveToTrash.confirm}
    busyLabel={trashCopy.moveToTrash.busy}
    onConfirm={async () => {
      if (!trashId) return;
      try {
        await store.trash([trashId]);
      } catch {
        notice.error(trashCopy.moveToTrash.bulkError(1));
      }
    }}
    onClose={() => (trashId = undefined)}
  />
{/if}

<style>
  .quick-menu {
    position: fixed;
    z-index: 60;
    min-width: 9.5rem;
    padding: 0.25rem;
    background: var(--nk-base);
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.875rem;
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.55);
    animation: quick-menu-in 120ms ease-out both;
  }

  @keyframes quick-menu-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .quick-menu {
      animation: none;
    }
  }
</style>
