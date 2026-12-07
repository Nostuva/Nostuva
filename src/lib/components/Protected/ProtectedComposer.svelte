<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { reviewProtectedFiles } from "$lib/privacy/protectedFiles";
  import { earliestCaptureDate } from "$lib/privacy/reviewImport";
  import { Icon } from "$components";
  import { close } from "$icons";
  import {
    cancelProtectedUploads,
    sessionCreateMemory,
    uploadProtectedFile,
  } from "$lib/commands";
  import { bodyFromPlainText } from "$lib/utils/protectedBody";
  import type { ProtectedNewMemory, ProtectedUpload } from "$lib/types";

  type Kind = ProtectedNewMemory["kind"];

  let {
    spaceId,
    epoch,
    initialFiles = [],
    kinds,
    onCreated,
    onCancel,
  }: {
    spaceId: string;
    epoch: number;
    initialFiles?: File[];
    kinds?: Kind[];
    onCreated: () => void | Promise<void>;
    onCancel: () => void;
  } = $props();

  const KINDS = $derived(
    (
      [
        { kind: "note", label: "Note" },
        { kind: "todo", label: "To-do" },
        { kind: "link", label: "Link" },
        { kind: "file", label: "File" },
      ] as { kind: Kind; label: string }[]
    ).filter(option => !kinds || kinds.includes(option.kind)),
  );

  let kind = $state<Kind>(
    untrack(() => kinds?.[0] ?? (initialFiles.length ? "file" : "note")),
  );
  let title = $state("");
  let body = $state("");
  let url = $state("");
  let tasks = $state("");
  let files = $state<File[]>(untrack(() => initialFiles));
  let fileInput = $state<HTMLInputElement>();
  onDestroy(() => fileInput?.remove());
  let saving = $state(false);
  let failure = $state("");
  let progress = $state("");

  const canSave = $derived.by(() => {
    if (kind === "link") return url.trim().length > 0;
    if (kind === "file") return files.length > 0;
    if (kind === "todo")
      return tasks.trim().length > 0 || title.trim().length > 0;
    return title.trim().length > 0 || body.trim().length > 0;
  });

  function pickFiles(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    files = Array.from(input.files ?? []);
  }

  async function sealFiles(): Promise<{
    uploads: ProtectedUpload[];
    captureDate: number | null;
  }> {
    const uploads: ProtectedUpload[] = [];
    try {
      const captureDate = await earliestCaptureDate(files);
      const reviewed = await reviewProtectedFiles(files);
      for (const [index, file] of reviewed.entries()) {
        const upload = await uploadProtectedFile(spaceId, epoch, file, sent => {
          const percent = Math.floor((sent / Math.max(file.size, 1)) * 100);
          progress = `Sealing ${index + 1} of ${reviewed.length}: ${percent}%`;
        });
        uploads.push(upload);
      }
      return { uploads, captureDate };
    } catch (error) {
      await cancelProtectedUploads(spaceId, epoch, uploads);
      throw error;
    }
  }

  async function save() {
    saving = true;
    failure = "";
    progress = "";
    let uploads: ProtectedUpload[] = [];
    try {
      const sealed =
        kind === "file"
          ? await sealFiles()
          : { uploads: [], captureDate: null };
      uploads = sealed.uploads;
      await sessionCreateMemory(spaceId, epoch, {
        kind,
        title: title.trim() || undefined,
        body:
          kind === "note" ? (bodyFromPlainText(body) ?? undefined) : undefined,
        sourceUrl: kind === "link" ? url.trim() : undefined,
        taskTexts: kind === "todo" ? tasks.split("\n") : undefined,
        files: uploads,
        captureDate: sealed.captureDate ?? undefined,
      });
      await onCreated();
    } catch (e) {
      await cancelProtectedUploads(spaceId, epoch, uploads);
      failure = typeof e === "string" ? e : "Couldn't save this memory";
    } finally {
      saving = false;
      progress = "";
    }
  }
</script>

<form
  class="mb-6 flex flex-col gap-3 rounded-(--nk-radius-card) border border-white/8 bg-white/3 p-4"
  aria-label="New protected memory"
  onsubmit={event => {
    event.preventDefault();
    if (canSave && !saving) void save();
  }}
>
  <div class="flex items-center justify-between gap-2">
    <div class="flex gap-1.5" role="radiogroup" aria-label="Kind of memory">
      {#each KINDS as option (option.kind)}
        <button
          type="button"
          role="radio"
          aria-checked={kind === option.kind}
          onclick={() => (kind = option.kind)}
          class="rounded-full border px-3 py-1 text-xs transition-colors {kind ===
          option.kind
            ? 'border-white/30 bg-white/10 text-white'
            : 'border-white/8 text-white/50 hover:text-white/80'}"
        >
          {option.label}
        </button>
      {/each}
    </div>
    <button
      type="button"
      onclick={onCancel}
      aria-label="Close"
      class="rounded-full p-1.5 text-white/50 hover:text-white/80"
    >
      <Icon icon={close} class="size-4" />
    </button>
  </div>

  {#if kind !== "link" && kind !== "file"}
    <input
      type="text"
      bind:value={title}
      placeholder="Title"
      aria-label="Title"
      class="w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-white/90 placeholder-white/40 outline-none focus:border-white/30"
    />
  {/if}

  {#if kind === "note"}
    <textarea
      bind:value={body}
      rows="5"
      placeholder="Write something"
      aria-label="Note"
      class="w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-white/90 placeholder-white/40 outline-none focus:border-white/30"
    ></textarea>
  {:else if kind === "todo"}
    <textarea
      bind:value={tasks}
      rows="4"
      placeholder="One task per line"
      aria-label="Tasks"
      class="w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-white/90 placeholder-white/40 outline-none focus:border-white/30"
    ></textarea>
  {:else if kind === "link"}
    <input
      type="url"
      bind:value={url}
      placeholder="https://"
      aria-label="Address"
      class="w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-white/90 placeholder-white/40 outline-none focus:border-white/30"
    />
    <input
      type="text"
      bind:value={title}
      placeholder="Title (optional)"
      aria-label="Title"
      class="w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-white/90 placeholder-white/40 outline-none focus:border-white/30"
    />
  {:else}
    <input
      type="file"
      bind:this={fileInput}
      multiple
      onchange={pickFiles}
      aria-label="Files"
      data-protected-space-id={spaceId}
      class="text-sm text-white/70 file:mr-3 file:rounded-full file:border file:border-white/15 file:bg-white/5 file:px-3 file:py-1 file:text-xs file:text-white/80"
    />
  {/if}

  {#if files.length}
    <ul aria-label="Files ready to add" class="space-y-1 text-sm text-white/70">
      {#each files as file}
        <li class="break-all">{file.name}</li>
      {/each}
    </ul>
  {/if}

  {#if progress}
    <p class="text-xs text-white/60" role="status">{progress}</p>
  {/if}
  {#if failure}
    <p class="text-xs text-red-400" role="alert">{failure}</p>
  {/if}

  <div class="flex justify-end">
    <button
      type="submit"
      disabled={!canSave || saving}
      class="rounded-full border border-white/20 bg-white/10 px-4 py-1.5 text-sm text-white transition-colors hover:bg-white/15 disabled:cursor-not-allowed disabled:opacity-40"
    >
      {saving ? "Sealing…" : "Add to space"}
    </button>
  </div>
</form>
