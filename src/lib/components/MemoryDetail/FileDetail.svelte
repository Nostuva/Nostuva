<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import TagManager from "$lib/components/TagManager.svelte";
  import SystemTagUI from "$lib/components/SystemTagUI.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import {
    filePdf,
    fileArchive,
    fileDocument,
    download,
  } from "$lib/assets/icons";
  import type { MemoryDetailProps } from "$lib/types";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { notice } from "$runes";
  import { memoryStore } from "$lib/memoryStore";
  import { STILL_RESTORING, stillRestoring } from "$lib/runes/restoring.svelte";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { notifySaveCopyFailure } from "$lib/activity/copyNotice";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import { documentInfo, fileMeta } from "../MemoryCard/documentProps";

  let { memory, tags, tagMetas, todoMeta, persistence }: MemoryDetailProps =
    $props();

  const attachmentId = $derived(memory.attachments?.[0]?.id);
  const store = memoryStore();
  const canOpenExternally = $derived(
    !!attachmentId && getOsType() !== "ios" && store.allows("openFileOutside"),
  );
  const canSaveCopy = $derived(!!attachmentId && store.allows("saveCopy"));
  const restoring = $derived(stillRestoring(attachmentId));
  let busy = $state<"open" | "save" | null>(null);

  async function openInAnotherApp() {
    if (!attachmentId || busy || restoring || !store.allows("openFileOutside"))
      return;
    busy = "open";
    try {
      await store.files.openOutside(attachmentId);
    } catch (error) {
      notice.error("No app opened the file", errorDetails(error));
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

  let title = $derived(memory.title || "");
  let description = $derived(memory.description || "");

  const fileInfo = $derived(documentInfo(memory, "File"));

  const iconType = $derived.by(() => {
    const m = fileInfo.mimeType;
    if (!m) return "document";
    if (m === "application/pdf") return "pdf";
    if (
      m.includes("zip") ||
      m.includes("archive") ||
      m.includes("tar") ||
      m.includes("gzip")
    )
      return "archive";
    return "document";
  });

  async function handleSave() {
    if (!persistence) return;
    persistence.schedulePatch({
      title: title || undefined,
      description: description || undefined,
    });
    await persistence.flushNow();
  }
  const spelling = store.allows("systemSpelling");
</script>

<div class="grid grid-cols-1 gap-6 lg:grid-cols-[1fr_380px]">
  <!-- Main file display -->
  <div
    style="view-transition-name: memory-{memory.id};"
    class="rounded-3xl border border-white/5 bg-(--nk-surface) p-8"
  >
    <div class="flex flex-col items-center py-8 text-center">
      <div
        class="mb-6 flex h-24 w-24 items-center justify-center rounded-2xl bg-(--nk-surface-raised)"
      >
        {#if iconType === "pdf"}
          <Icon icon={filePdf} class="size-12 text-red-400" />
        {:else if iconType === "archive"}
          <Icon icon={fileArchive} class="size-12 text-yellow-400" />
        {:else}
          <Icon icon={fileDocument} class="size-12 text-blue-400" />
        {/if}
      </div>

      <h2 class="mb-2 text-xl font-semibold text-white" data-copy="file name">
        {fileInfo.name}
      </h2>

      <div class="flex items-center gap-3 text-sm text-white/50">
        <span>{fileMeta(fileInfo)}</span>
        {#if fileInfo.mimeType}
          <span class="h-1 w-1 rounded-full bg-white/45"></span>
          <span>{fileInfo.mimeType}</span>
        {/if}
      </div>

      {#if attachmentId}
        <div class="mt-8 flex flex-wrap items-center justify-center gap-3">
          {#if canOpenExternally}
            <button
              type="button"
              aria-disabled={busy !== null}
              disabled={restoring}
              title={restoring ? STILL_RESTORING : undefined}
              onclick={openInAnotherApp}
              class="flex min-h-11 items-center gap-2 rounded-xl bg-(--nk-cyan) px-6 py-3 text-sm font-medium text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy === "open" ? "Opening" : "Open in another app"}
            </button>
          {/if}
          {#if canSaveCopy}<button
              type="button"
              aria-disabled={busy !== null}
              disabled={restoring}
              title={restoring ? STILL_RESTORING : undefined}
              onclick={saveCopy}
              class="flex min-h-11 items-center gap-2 rounded-xl border border-white/15 px-6 py-3 text-sm font-medium text-white/85 transition-colors hover:border-white/30 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <Icon icon={download} class="size-5" />
              {busy === "save" ? "Saving" : "Save a copy"}
            </button>{/if}
        </div>
        {#if restoring}<p class="mt-3 text-sm text-white/60" role="note">
            {STILL_RESTORING}
          </p>{/if}
      {/if}
    </div>
  </div>

  <!-- Sidebar -->
  <div class="space-y-4">
    <div class="rounded-2xl border border-white/5 bg-(--nk-surface) p-5">
      <h3 class="mb-4 text-sm font-medium text-white">Details</h3>

      <div class="mb-4">
        <label
          for="title"
          class="mb-1.5 block text-xs font-medium text-[#A1A1AA]">Title</label
        >
        <input
          spellcheck={spelling ? undefined : false}
          {@attach sealedText(!spelling)}
          id="title"
          type="text"
          bind:value={title}
          placeholder="Add a title…"
          class="min-h-11 w-full rounded-xl border border-white/10 bg-black/20 px-4 py-2.5 text-sm text-white placeholder-white/50 transition-colors focus:border-(--nk-cyan)/50 focus:outline-none"
        />
      </div>

      <div class="mb-4">
        <label
          for="description"
          class="mb-1.5 block text-xs font-medium text-[#A1A1AA]"
          >Description</label
        >
        <textarea
          spellcheck={spelling ? undefined : false}
          {@attach sealedText(!spelling)}
          id="description"
          bind:value={description}
          placeholder="Add a description…"
          rows="4"
          class="w-full resize-none rounded-xl border border-white/10 bg-black/20 px-4 py-2.5 text-sm text-white placeholder-white/50 transition-colors focus:border-(--nk-cyan)/50 focus:outline-none"
        ></textarea>
      </div>

      <button
        onclick={handleSave}
        disabled={persistence?.isSaving}
        class="min-h-11 w-full rounded-xl bg-(--nk-cyan) px-4 py-2.5 text-sm font-medium text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) disabled:opacity-50"
      >
        {persistence?.isSaving ? "Saving…" : "Save Changes"}
      </button>
    </div>

    {#if tags.includes("todo") || tags.includes("reminder")}
      <SystemTagUI memoryId={memory.id} {tags} {todoMeta} />
    {/if}

    <div class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4">
      <h3 class="mb-3 text-sm font-medium text-white">Tags</h3>
      <TagManager memoryId={memory.id} {tags} {tagMetas} canEnrich={false} />
    </div>

    <div
      class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4 text-xs text-white/50"
    >
      <div class="space-y-2">
        <div class="flex justify-between">
          <span>Type</span>
          <span class="capitalize">{memory.type}</span>
        </div>
        <div class="flex justify-between">
          <span>Created</span>
          <span>{formatDateTime(memory.created_at, { year: "always" })}</span>
        </div>
        <div class="flex justify-between">
          <span>Updated</span>
          <span>{formatDateTime(memory.updated_at, { year: "always" })}</span>
        </div>
      </div>
    </div>
  </div>
</div>
