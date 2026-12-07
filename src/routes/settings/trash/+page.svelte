<script lang="ts">
  import { Icon } from "$components";
  import { trash as trashIcon } from "$icons";
  import Place from "$lib/components/Places/Place.svelte";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import EmptyTrashConfirm from "$lib/components/Trash/EmptyTrashConfirm.svelte";
  import TrashRow from "$lib/components/Trash/TrashRow.svelte";
  import {
    noteDeleted,
    noteRestored,
    noteTrashConfirm,
    noteTrashHover,
  } from "$lib/components/Places/fx/signals.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import {
    deleteForGood,
    emptyTrashForGood,
    restoreFromTrash,
  } from "$lib/trash/actions";
  import { daysLeft, daysLeftText, trashCopy } from "$lib/trash/copy";
  import { heldAttachmentUrl } from "$lib/utils/sealedAttachment";
  import {
    memoryDisplayTitle,
    memoryTypeLabel,
  } from "$lib/utils/memoryTypeLabel";
  import type { TrashedMemory } from "$lib/commands/trash";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();

  let confirming = $state<"empty" | string | null>(null);
  let busy = $state(false);

  useLayer(
    "modal",
    () => confirming !== null,
    () => {
      if (!busy) confirming = null;
    },
  );

  const now = $derived.by(() => {
    void data.trashed;
    return Date.now();
  });
  const count = $derived(data.trashed.length);

  $effect(() => {
    noteTrashConfirm(confirming);
    return () => {
      noteTrashConfirm(null);
      noteTrashHover(null);
    };
  });

  function restore(id: string) {
    noteRestored([id]);
    return restoreFromTrash([id]);
  }

  function deleteOne(id: string) {
    noteDeleted([id]);
    return deleteForGood([id]);
  }

  function emptyAll() {
    noteDeleted(data.trashed.map(memory => memory.id));
    return emptyTrashForGood();
  }

  function thumbnailOf(memory: TrashedMemory): string | null {
    const attachment = memory.attachments?.[0];
    return memory.type === "image" && attachment
      ? heldAttachmentUrl(attachment)
      : null;
  }

  async function settle(work: () => Promise<boolean>) {
    busy = true;
    try {
      if (await work()) confirming = null;
    } finally {
      busy = false;
    }
  }
</script>

<Place id="trash" blurb={trashCopy.page.intro} blurbId={SETTING_IDS.trash}>
  {#if data.loadFailed}
    <Notice tone="error" role="alert">{trashCopy.toasts.loadFailed}</Notice>
  {:else if count === 0}
    <div class="py-10 text-center">
      <Icon icon={trashIcon} class="mx-auto mb-4 size-8 text-white/15" />
      <h2 class="nk-title text-[1.2rem]">{trashCopy.page.emptyHeading}</h2>
    </div>
  {:else}
    <div class="mb-2 flex min-h-11 items-center justify-between gap-3">
      <p class="nk-label" aria-live="polite">
        {count}
        {count === 1 ? "memory" : "memories"}
      </p>
      {#if confirming !== "empty"}
        <Btn kind="danger" onclick={() => (confirming = "empty")}>
          {trashCopy.page.emptyTrash}
        </Btn>
      {/if}
    </div>

    {#if confirming === "empty"}
      <EmptyTrashConfirm
        {count}
        {busy}
        onCancel={() => (confirming = null)}
        onConfirm={() => void settle(emptyAll)}
      />
    {/if}

    <ul class="divide-y divide-white/6" aria-label="Memories in Trash">
      {#each data.trashed as memory (memory.id)}
        {@const days = daysLeft(memory.deleted_at, now)}
        <TrashRow
          id={memory.id}
          title={memoryDisplayTitle(memory)}
          type={memory.type}
          typeLabel={memoryTypeLabel(memory.type)}
          daysLeft={days}
          daysLeftLabel={daysLeftText(days)}
          thumbnail={thumbnailOf(memory)}
          confirming={confirming === memory.id}
          {busy}
          onRestore={() => restore(memory.id)}
          onAskDelete={() => (confirming = memory.id)}
          onCancelDelete={() => (confirming = null)}
          onConfirmDelete={() => settle(() => deleteOne(memory.id))}
          onHover={noteTrashHover}
        />
      {/each}
    </ul>
  {/if}
</Place>
