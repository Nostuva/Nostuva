<script lang="ts">
  import NoteCard from "$lib/components/MemoryCard/NoteCard.svelte";
  import { cardRenderers } from "$lib/components/MemoryCard/registry";
  import type { VaultPeek } from "$lib/runes/memoryPaging.svelte";
  import type { Memory } from "$types";
  import ProtectedPeekCard from "./ProtectedPeekCard.svelte";
  import { peekThumbnailOf } from "$lib/scene/warmStill";
  import { paintThumbnail, thumbnailMissing } from "$lib/scene/stillCache";

  let {
    memory,
    vault = null,
  }: { memory: Memory | null; vault?: VaultPeek | null } = $props();

  const thumbnail = $derived.by(() => {
    const url = memory ? peekThumbnailOf(memory) : null;
    return url && !thumbnailMissing(url) ? url : null;
  });
  const isDocument = $derived(memory?.type === "document");
  let painted = $state<string | null>(null);
  let failed = $state<string | null>(null);
  const Card = $derived(
    memory ? (cardRenderers[memory.type] ?? NoteCard) : null,
  );
</script>

<div class="peek" aria-hidden="true" inert>
  {#if vault}
    <div class="peek-card">
      <ProtectedPeekCard {vault} />
    </div>
  {:else if memory && Card}
    {#if thumbnail && failed !== thumbnail}
      <canvas
        class="peek-picture"
        class:peek-page={isDocument}
        class:hidden={painted !== thumbnail}
        {@attach paintThumbnail(
          thumbnail,
          () => (painted = thumbnail),
          () => (failed = thumbnail),
        )}
      ></canvas>
    {/if}
    {#if painted !== thumbnail || !thumbnail}
      <div class="peek-card">
        <Card {memory} variant="standard" />
      </div>
    {/if}
  {/if}
</div>

<style>
  .peek {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: calc(var(--app-safe-area-top, 0px) + 4.5rem) 1.25rem
      calc(var(--app-safe-area-bottom, 0px) + 2rem);
    background: var(--nk-base);
    overflow: hidden;
  }

  .peek-picture {
    width: min(100%, 28rem);
    height: auto;
    border-radius: 1.5rem;
  }

  .peek-page {
    background: #fff;
    border-radius: 14px;
  }

  .peek-card {
    width: min(100%, 28rem);
    max-height: 100%;
    overflow: hidden;
    border-radius: var(--nk-radius-card);
  }
</style>
