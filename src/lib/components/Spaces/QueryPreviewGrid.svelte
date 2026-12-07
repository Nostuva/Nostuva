<script lang="ts">
  import MemoryTile from "$lib/components/MemoryCard/MemoryTile.svelte";
  import { getMemoryGrid, memoryGridClass } from "$lib/runes/memoryGrid.svelte";
  import type { Memory } from "$lib/types";
  import type { SpaceQueryPreview } from "$lib/commands/automaticSpaces";
  let {
    memories,
    preview,
  }: { memories: Memory[]; preview: SpaceQueryPreview | null } = $props();
  const grid = getMemoryGrid();
  let visibleCount = $state(128);
  const shown = $derived(memories.slice(0, visibleCount));
  const joins = $derived(new Set(preview?.joining));
  const leaves = $derived(new Set(preview?.leaving));
  const handAdded = $derived(new Set(preview?.hand_added));
  const meaning = $derived(new Set(preview?.found_by_meaning));
  $effect(() => {
    void memories;
    visibleCount = 128;
  });
  function watchMore(node: HTMLElement) {
    const observer = new IntersectionObserver(
      entries => {
        if (entries.some(entry => entry.isIntersecting)) visibleCount += 128;
      },
      { rootMargin: "400px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }
</script>

<div class={memoryGridClass("compact")} {@attach grid.observe}>
  {#if grid.ready}
    {#each shown as memory, index (memory.id)}
      <MemoryTile
        {memory}
        {index}
        openable={false}
        onOpen={event => event.preventDefault()}
        highlighted={joins.has(memory.id)}
        dimmed={leaves.has(memory.id)}
        cornerBadge={joins.has(memory.id)
          ? "Joins"
          : leaves.has(memory.id)
            ? "Leaves"
            : undefined}
        badge={handAdded.has(memory.id)
          ? "Added by hand"
          : meaning.has(memory.id)
            ? "Found by meaning"
            : undefined}
      />
    {/each}
  {/if}
</div>
{#if shown.length < memories.length}<div
    aria-hidden="true"
    class="h-px"
    {@attach watchMore}
  ></div>{/if}
