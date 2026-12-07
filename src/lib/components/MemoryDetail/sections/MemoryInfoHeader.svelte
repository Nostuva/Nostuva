<script lang="ts">
  import { memoryStore } from "$lib/memoryStore";
  import { sealedText } from "$lib/attachments/sealedText";
  import type { Memory } from "$lib/types/memories";
  import type { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";

  let {
    memory,
    facts,
    persistence,
  }: {
    memory: Memory;
    facts: string;
    persistence?: MemoryPersistenceController;
  } = $props();
  let title = $derived(memory.title ?? "");

  const store = memoryStore();
  const spelling = store.allows("systemSpelling");
</script>

<header class="info-header">
  <input
    spellcheck={spelling ? undefined : false}
    {@attach sealedText(!spelling)}
    aria-label="Memory title"
    placeholder="Untitled memory"
    maxlength={memory.type === "note" ? 124 : 35}
    bind:value={title}
    oninput={e => persistence?.schedulePatch({ title: e.currentTarget.value })}
  />
  <p>
    {facts}
  </p>
</header>

<style>
  .info-header {
    padding: 0.25rem 1.25rem 1.125rem;
  }
  @media (min-width: 900px) {
    input {
      max-width: calc(100% - 5.25rem);
    }
  }
  input {
    width: 100%;
    min-height: 2.75rem;
    padding: 0;
    border: 0;
    border-radius: 0.25rem;
    background: transparent;
    color: rgb(255 255 255 / 0.9);
    font-family: var(--font-serif);
    font-size: 1.375rem;
    font-weight: 400;
    text-overflow: ellipsis;
  }
  input:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 4px;
  }
  p {
    margin-top: 0.125rem;
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
    font-size: 0.78125rem;
    font-variant-numeric: tabular-nums;
    line-height: 1.6;
    overflow-wrap: anywhere;
  }
</style>
