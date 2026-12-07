<script lang="ts">
  import { page } from "$app/state";
  import { MemoryTile } from "$components";
  import { enterPlace, liftScope } from "$lib/components/Field";
  import {
    memoryGridClass,
    MemoryGrid,
    setMemoryGrid,
  } from "$lib/runes/memoryGrid.svelte";
  import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
  import type { PageProps } from "./$types";
  import { listMemoriesWithAttachments } from "$lib/db";
  import type { Memory } from "$types";

  let { data }: PageProps = $props();
  let wholeLibrary = $state.raw<Memory[]>([]);
  void listMemoriesWithAttachments().then(rows => (wholeLibrary = rows));
  const libraryRows = $derived(data.memories ?? wholeLibrary);

  const requested = page.url.searchParams.get("n");
  const shown = $derived(
    requested === "all"
      ? libraryRows
      : libraryRows.slice(0, Number(requested) || 60),
  );

  const fake = page.url.searchParams.get("grid") === "fake";
  const FAKE_HEIGHTS = [104, 148, 188, 128, 168];

  const grid = new MemoryGrid();
  setMemoryGrid(grid);
  grid.selectable = false;
  grid.listContext = () => ({
    source: "dashboard",
    url: window.location.pathname,
    ids: shown.map(memory => memory.id),
  });
</script>

<div
  class="min-h-screen bg-zinc-950 px-3 pt-[max(0.75rem,var(--native-safe-area-top,0px))] pb-3 sm:px-4"
>
  <header class="mb-4 flex items-center justify-between gap-4">
    <h1 class="font-serif text-xl text-white">Library</h1>
    <button
      type="button"
      onclick={() => enterPlace(fake ? "/dev-field?grid=fake" : "/dev-field")}
      class="rounded-lg bg-(--nk-cyan) px-4 py-2 text-sm font-medium text-zinc-950 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
      data-enter-field>Enter the field</button
    >
  </header>

  <div
    class={fake
      ? "grid grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] gap-x-2"
      : memoryGridClass(memoryLayout.current)}
    {@attach grid.observe}
    {@attach liftScope}
  >
    {#if fake}
      {#each shown as memory, index (memory.id)}
        <div class="memory-card mb-2" data-memory-id={memory.id}>
          <div
            class="block overflow-hidden rounded-(--nk-radius-compact) border border-white/5 bg-(--nk-surface) p-3 text-sm text-white/70"
            style:height="{FAKE_HEIGHTS[index % FAKE_HEIGHTS.length]}px"
          >
            {memory.title || memory.type}
          </div>
        </div>
      {/each}
    {:else if grid.ready}
      {#each shown as memory, index (memory.id)}
        <MemoryTile {memory} {index} />
      {/each}
    {/if}
  </div>
</div>
