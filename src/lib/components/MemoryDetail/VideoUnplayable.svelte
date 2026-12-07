<script lang="ts">
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import Icon from "$lib/components/Icon.svelte";
  import { download } from "$lib/assets/icons";
  import { memoryStore } from "$lib/memoryStore";
  import { STILL_RESTORING, stillRestoring } from "$lib/runes/restoring.svelte";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { notifySaveCopyFailure } from "$lib/activity/copyNotice";
  import { notice } from "$runes";

  let {
    attachmentId,
    slow = false,
  }: { attachmentId?: string; slow?: boolean } = $props();

  const store = memoryStore();
  const canOpenExternally = $derived(
    !!attachmentId && getOsType() !== "ios" && store.allows("openFileOutside"),
  );
  const canSaveCopy = $derived(!!attachmentId && store.allows("saveCopy"));
  const restoring = $derived(stillRestoring(attachmentId));
  let busy = $state<"open" | "save" | null>(null);

  async function openInSystemPlayer() {
    if (!attachmentId || busy || restoring || !store.allows("openFileOutside"))
      return;
    busy = "open";
    try {
      await store.files.openOutside(attachmentId);
    } catch (error) {
      notice.error(
        "No app opened the video",
        `Install a player that opens this format, such as VLC, then try again, or save a copy.\n\n${errorDetails(error)}`,
      );
    } finally {
      busy = null;
    }
  }

  async function saveCopy() {
    if (!attachmentId || busy || restoring || !store.allows("saveCopy")) return;
    busy = "save";
    try {
      const saved = await store.files.saveCopy(attachmentId);
      if (saved) notice.silent("Copy saved");
    } catch (error) {
      notifySaveCopyFailure(error, store.sealed);
    } finally {
      busy = null;
    }
  }
</script>

<div
  role={slow ? "status" : "alert"}
  class="absolute inset-x-4 bottom-4 z-20 flex flex-col items-center gap-3 rounded-2xl bg-black/80 p-4 text-center backdrop-blur"
>
  <p class="text-sm text-white/80">
    {#if restoring}
      {STILL_RESTORING}. Enter the Space's old password to finish.
    {:else}
      {slow
        ? "This video is taking a long time to start."
        : "This device can't play this video here."}
      {canOpenExternally
        ? "Open it in your system player, or save a copy."
        : "Save a copy to open it in another player."}
    {/if}
  </p>
  <div class="flex flex-wrap items-center justify-center gap-2">
    {#if canOpenExternally}
      <button
        type="button"
        aria-disabled={busy !== null}
        disabled={restoring}
        title={restoring ? STILL_RESTORING : undefined}
        onclick={openInSystemPlayer}
        class="min-h-11 rounded-xl bg-(--nk-cyan) px-5 text-sm font-medium text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) disabled:cursor-not-allowed disabled:opacity-50"
      >
        {busy === "open" ? "Opening" : "Open in system player"}
      </button>
    {/if}
    {#if canSaveCopy}
      <button
        type="button"
        aria-disabled={busy !== null}
        disabled={restoring}
        title={restoring ? STILL_RESTORING : undefined}
        onclick={saveCopy}
        class="flex min-h-11 items-center gap-2 rounded-xl border border-white/15 px-5 text-sm font-medium text-white/85 transition-colors hover:border-white/30 disabled:cursor-not-allowed disabled:opacity-50"
      >
        <Icon icon={download} class="size-5" />
        {busy === "save" ? "Saving" : "Save a copy"}
      </button>
    {/if}
  </div>
</div>
