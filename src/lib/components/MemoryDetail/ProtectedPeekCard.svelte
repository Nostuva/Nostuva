<script lang="ts">
  import LockedCard from "$lib/components/MemoryCard/LockedCard.svelte";
  import NoteCard from "$lib/components/MemoryCard/NoteCard.svelte";
  import { cardRenderers } from "$lib/components/MemoryCard/registry";
  import type { VaultPeek } from "$lib/runes/memoryPaging.svelte";
  import { setProtectedScope } from "$lib/runes/protectedScope";
  import { memoryOfProtectedCard } from "$lib/utils/protectedMemory";

  let { vault }: { vault: VaultPeek } = $props();

  setProtectedScope({
    get spaceId() {
      return vault.spaceId;
    },
    get epoch() {
      return vault.epoch;
    },
  });

  const memory = $derived(memoryOfProtectedCard(vault.card));
  const Card = $derived(
    vault.card.media_unreadable
      ? LockedCard
      : (cardRenderers[memory.type] ?? NoteCard),
  );
</script>

<Card {memory} variant="standard" />
