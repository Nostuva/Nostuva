<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { goto, invalidate } from "$app/navigation";
  import MemoryDetailView from "../../../[id]/MemoryDetailView.svelte";
  import { createProtectedMemoryStore, setMemoryStore } from "$lib/memoryStore";
  import { detailDataOfProtected } from "$lib/memoryStore/protectedDetail";
  import { hasUnsaved, saveHeldEdits } from "$lib/memoryStore/protectedRescue";
  import { refusePlainWrites } from "$lib/memoryStore/plainWriteGuard";
  import { deliverNoteFiles } from "$lib/memoryStore/noteFileIntake";
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import {
    dropIfStillEmpty,
    isBlankNote,
    isFreshNote,
  } from "$lib/memoryStore/protectedCreate";
  import { setProtectedScope } from "$lib/runes/protectedScope";
  import { notice } from "$lib/runes/activity.svelte";
  import { registerProtectedFlush } from "$lib/utils/protectedFlush";
  import { sessionSpaces } from "$runes";
  import type { PageData } from "./$types";

  let { data }: { data: PageData } = $props();

  const spaceId = untrack(() => data.spaceId);
  onDestroy(refusePlainWrites());
  onDestroy(() => {
    const memoryId = data.detail.card.id;
    const epoch = data.detail.space_epoch;
    const page = view;
    if (!page || !isFreshNote(memoryId)) return;
    void page
      .flushEdits()
      .then(saved => {
        if (saved && isBlankNote(page.currentValues()))
          return dropIfStillEmpty(spaceId, epoch, memoryId);
      })
      .catch(() => {});
  });
  setProtectedScope({
    spaceId,
    get epoch() {
      return data.detail.space_epoch;
    },
  });
  setMemoryStore(
    untrack(() =>
      createProtectedMemoryStore({
        spaceId,
        epoch: data.detail.space_epoch,
        detail: () => data.detail,
      }),
    ),
  );

  let view = $state<{
    flushEdits: () => Promise<boolean>;
    currentValues: () => { title?: string; body?: string };
  }>();
  const detailData = $derived(detailDataOfProtected(data.detail));
  const stillUnlocked = $derived(sessionSpaces.has(spaceId));

  const navigation = {
    list: () => data.list,
    href: (id: string) => `/vault/${spaceId}/${id}`,
    backHref: `/vault/${spaceId}`,
    vaultPeek: (id: string) => {
      const card = data.neighbourCards.find(candidate => candidate.id === id);
      return card && data.epoch !== null
        ? { card, spaceId, epoch: data.epoch }
        : null;
    },
  };

  $effect(() => {
    if (!stillUnlocked) void goto("/");
  });

  $effect(() => {
    const { card, space_epoch, head_ids } = data.detail;
    const files = protectedFilePick.take(
      spaceId,
      space_epoch,
      card.id,
      head_ids?.toSorted().join(","),
    );
    if (files) deliverNoteFiles(card.id, files);
  });

  onMount(() => {
    if (hasUnsaved(spaceId)) {
      void saveHeldEdits(spaceId, data.detail.space_epoch).then(
        ({ saved, refused }) => {
          if (refused > 0)
            notice.error(
              "Some changes made before the space locked weren't saved",
              "The memory changed on another device. They stay in memory until you close the app.",
            );
          if (saved === 0) return;
          notice.silent("Saved the changes made before the space locked");
          void invalidate(`vault:memory:${data.detail.card.id}`);
        },
      );
    }
    return registerProtectedFlush(spaceId, async () =>
      view ? view.flushEdits() : true,
    );
  });
</script>

<MemoryDetailView bind:this={view} data={detailData} {navigation} />
