<script lang="ts">
  import { goto, invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { arrowLeft, trash as trashIcon } from "$icons";
  import { Icon } from "$components";
  import VaultField from "$lib/components/Protected/VaultField.svelte";
  import EmptyTrashConfirm from "$lib/components/Trash/EmptyTrashConfirm.svelte";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import TrashRow from "$lib/components/Trash/TrashRow.svelte";
  import { sessionDeleteTrashed, sessionRestoreMemories } from "$lib/commands";
  import { daysLeft, daysLeftText, trashCopy } from "$lib/trash/copy";
  import { backClickHandler } from "$lib/utils";
  import { attachmentUrl } from "$lib/utils/attachmentUrl";
  import { memoryTypeLabel } from "$lib/utils/memoryTypeLabel";
  import { protectedMemoryTitle } from "$lib/utils/protectedText";
  import { sessionSpaces, notice } from "$runes";
  import type { ProtectedMemoryCard } from "$lib/types";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();

  let confirming = $state<string | null>(null);
  let busy = $state(false);
  let emptying = $state<string[] | null>(null);

  const space = $derived(data.space);
  const spaceHref = $derived(`/vault/${space.id}`);
  const stillUnlocked = $derived(sessionSpaces.has(space.id));
  const count = $derived(data.trashed.length);
  const now = $derived.by(() => {
    void data.trashed;
    return Date.now();
  });

  $effect(() => {
    if (!stillUnlocked) void goto("/");
  });

  function thumbnailOf(card: ProtectedMemoryCard): string | null {
    const image =
      card.type === "image"
        ? card.attachments.find(a => a.mime_type.startsWith("image/"))
        : undefined;
    return image ? attachmentUrl(image.thumbnail_id ?? image.id) : null;
  }

  function refreshViews() {
    return Promise.all([invalidate("vault:trash"), invalidate("vault:space")]);
  }

  async function restore(id: string) {
    if (busy || emptying) return;
    try {
      await sessionRestoreMemories(space.id, space.epoch, [id]);
      await refreshViews();
      notice.silent(trashCopy.toasts.restored(1));
    } catch (e) {
      void logError(`Failed to restore a protected memory: ${String(e)}`);
      notice.error(trashCopy.toasts.restoreFailed);
    }
  }

  async function deleteNow(ids: string[], all = false) {
    if (busy || ids.length === 0) return;
    busy = true;
    try {
      await sessionDeleteTrashed(space.id, space.epoch, ids);
      await refreshViews();
      confirming = null;
      emptying = null;
      notice.silent(trashCopy.toasts.deletedForGood(ids.length));
    } catch (e) {
      void logError(`Failed to delete a protected memory: ${String(e)}`);
      notice.error(
        all ? trashCopy.toasts.emptyFailed : trashCopy.toasts.deleteFailed,
      );
    } finally {
      busy = false;
    }
  }
</script>

{#if stillUnlocked}
  <VaultField {space} />

  <section
    class="relative z-10 min-h-screen px-3 pt-[var(--app-safe-area-top)] pb-12"
  >
    <header
      class="sticky top-[var(--app-safe-area-top)] z-20 flex items-center justify-between pt-[var(--app-top-gap)] pb-4"
      data-field-quiet
    >
      <a
        href={spaceHref}
        onclick={backClickHandler(spaceHref)}
        class="group flex min-h-11 items-center gap-2 text-white/50 transition-all duration-400 hover:text-white/80"
      >
        <span
          class="flex size-8 items-center justify-center rounded-full border border-white/6 bg-white/3"
        >
          <Icon icon={arrowLeft} class="size-4" />
        </span>
        <span class="text-sm font-medium">Back</span>
      </a>
    </header>

    <main
      class="mx-auto max-w-2xl pt-2"
      data-testid="vault-trash"
      data-field-quiet
    >
      <h1 class="nk-title text-[1.75rem]">{trashCopy.page.title}</h1>
      <p class="nk-body mt-1.5">{trashCopy.vault.intro}</p>

      {#if count === 0}
        <div class="py-10 text-center">
          <Icon icon={trashIcon} class="mx-auto mb-4 size-8 text-white/15" />
          <h2 class="nk-title text-[1.2rem]">{trashCopy.page.emptyHeading}</h2>
          <p class="nk-body mt-1">{trashCopy.page.emptyLine}</p>
        </div>
      {:else}
        <div class="mt-6 mb-2 flex min-h-11 items-center justify-between gap-3">
          <p class="nk-label" aria-live="polite">
            {count}
            {count === 1 ? "memory" : "memories"}
          </p>
          {#if !emptying}
            <Btn
              kind="danger"
              disabled={busy}
              onclick={() => {
                confirming = null;
                emptying = data.trashed.map(item => item.card.id);
              }}>{trashCopy.page.emptyTrash}</Btn
            >
          {/if}
        </div>
        {#if emptying}
          <EmptyTrashConfirm
            count={emptying.length}
            {busy}
            onCancel={() => (emptying = null)}
            onConfirm={() => emptying && void deleteNow(emptying, true)}
          />
        {/if}
        <ul class="divide-y divide-white/6" aria-label="Memories in Trash">
          {#each data.trashed as item (item.card.id)}
            {@const days = daysLeft(item.deleted_at, now)}
            <TrashRow
              id={item.card.id}
              title={protectedMemoryTitle(item.card)}
              type={item.card.type}
              typeLabel={memoryTypeLabel(item.card.type)}
              daysLeft={days}
              daysLeftLabel={daysLeftText(days)}
              thumbnail={thumbnailOf(item.card)}
              sealed
              confirming={confirming === item.card.id}
              busy={busy || emptying !== null}
              onRestore={() => restore(item.card.id)}
              onAskDelete={() => (confirming = item.card.id)}
              onCancelDelete={() => (confirming = null)}
              onConfirmDelete={() => deleteNow([item.card.id])}
            />
          {/each}
        </ul>
      {/if}
    </main>
  </section>
{/if}
