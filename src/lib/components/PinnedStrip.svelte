<script lang="ts">
  import PinnedCard from "./MemoryCard/PinnedCard.svelte";
  import type { Memory } from "$types";

  let { memories }: { memories: Memory[] } = $props();

  let collapsed = $state(false);
  let expanded = $state(false);
</script>

{#if memories.length > 0}
  <section class="mb-2" aria-label="Pinned memories">
    <header class="flex h-8 items-center justify-between">
      <button
        type="button"
        aria-expanded={!collapsed}
        onclick={() => (collapsed = !collapsed)}
        class="hit-44 flex items-center gap-1.5 rounded-lg py-1 pr-2 text-[0.6875rem] font-medium tracking-wider text-white/50 uppercase transition-colors hover:text-white/65 focus-visible:ring-2 focus-visible:ring-white/15 focus-visible:outline-none"
      >
        <svg
          class={[
            "size-3.5 transition-transform duration-200",
            collapsed && "-rotate-90",
          ]}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <polyline points="6 9 12 15 18 9" />
        </svg>
        Pinned
        <span class="text-white/50">{memories.length}</span>
      </button>
      {#if !collapsed && memories.length > 2}
        <button
          type="button"
          onclick={() => (expanded = !expanded)}
          class="hit-44 rounded-lg px-2 py-1 text-[0.6875rem] text-white/50 transition-colors hover:text-white/65 focus-visible:ring-2 focus-visible:ring-white/15 focus-visible:outline-none"
        >
          {expanded ? "Less" : "All"}
        </button>
      {/if}
    </header>

    {#if !collapsed}
      <div
        class={[
          "flex gap-2",
          expanded
            ? "flex-wrap"
            : "[scrollbar-width:none] overflow-x-auto overscroll-x-contain [&::-webkit-scrollbar]:hidden",
        ]}
      >
        {#each memories as memory (memory.id)}
          <div class={["w-[10.5rem]", !expanded && "shrink-0"]}>
            <PinnedCard {memory} />
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}
