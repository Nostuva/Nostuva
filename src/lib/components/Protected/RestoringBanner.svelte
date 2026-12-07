<script lang="ts">
  import type { Memory } from "$types";
  import {
    askToFinishRemoval,
    restoringAttachments,
    unfinishedRemovals,
  } from "$lib/runes/restoring.svelte";

  let { memory, spaceId }: { memory?: Memory; spaceId?: string } = $props();

  const vaultSpaceId = $derived.by(() => {
    if (memory)
      return (memory.attachments ?? [])
        .map(attachment => restoringAttachments.get(attachment.id))
        .find(Boolean);
    return unfinishedRemovals.list.find(removal => removal.spaceId === spaceId)
      ?.vaultSpaceId;
  });
  const canFinish = $derived(
    !!vaultSpaceId &&
      unfinishedRemovals.list.some(
        removal => removal.vaultSpaceId === vaultSpaceId,
      ) &&
      !unfinishedRemovals.asking,
  );
</script>

{#if vaultSpaceId}
  <p
    role="status"
    class="mx-auto mt-3 flex w-fit items-center gap-3 rounded-full bg-white/10 py-1.5 pr-1.5 pl-4 text-sm text-white/80"
  >
    {memory
      ? "Still being restored. Enter the Space's old password to finish."
      : "Some files of this Space are still being restored."}
    {#if canFinish}<button
        type="button"
        onclick={() => askToFinishRemoval(vaultSpaceId)}
        class="min-h-8 rounded-full bg-white/15 px-3 text-white">Finish</button
      >{/if}
  </p>
{/if}
