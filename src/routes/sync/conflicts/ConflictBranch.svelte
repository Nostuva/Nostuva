<script lang="ts">
  import type { ConflictBranch, ConflictContentSummary } from "$commands";
  import { memoryTypeLabel } from "$lib/utils/memoryTypeLabel";
  import {
    branchDeviceLine,
    deletionNote,
    exactChangeTime,
    formatChangeTime,
    localChangeTime,
    missingFilesNote,
    summaryFacts,
    summaryTitle,
  } from "$lib/sync/conflictView";
  import type { PreviewState } from "$runes";

  interface Props {
    id: string;
    heading: string;
    branch: ConflictBranch;
    preview: PreviewState | undefined;
    missingFiles: number;
    summary: ConflictContentSummary | null;
    now: number;
  }

  let { id, heading, branch, preview, missingFiles, summary, now }: Props =
    $props();

  const titleId = $derived(`${id}-title`);
  const fileNote = $derived(missingFilesNote(missingFiles));
  const typeLabel = $derived(summary ? memoryTypeLabel(summary.kind) : null);
  const title = $derived(
    summary ? summaryTitle(summary, memoryTypeLabel(summary.kind)) : null,
  );
  const facts = $derived(summary ? summaryFacts(summary) : []);
</script>

<section
  aria-labelledby={titleId}
  class="flex min-w-0 flex-col gap-3 rounded-xl border border-white/6 bg-white/2 p-4"
  data-testid={`conflict-${id}`}
>
  <div class="flex items-start justify-between gap-3">
    <div class="min-w-0">
      <h3 id={titleId} class="text-sm font-medium text-white">{heading}</h3>
      <p class="nk-meta mt-0.5">{branchDeviceLine(branch)}</p>
    </div>
    {#if branch.deleted}
      <span
        class="shrink-0 rounded-full border border-red-400/30 bg-red-500/10 px-2.5 py-0.5 text-xs text-red-200"
      >
        Deleted
      </span>
    {/if}
  </div>

  <p class="nk-meta">
    <time
      datetime={exactChangeTime(branch.changedAt)}
      title={localChangeTime(branch.changedAt)}
    >
      {formatChangeTime(branch.changedAt, now)}
    </time>
  </p>

  {#if branch.deleted}
    <p class="text-sm text-white/62">
      {deletionNote(branch)}
    </p>
  {:else if !preview || preview.status === "loading"}
    <div class="space-y-2" aria-hidden="true">
      <div class="h-4 w-2/3 animate-pulse rounded bg-white/8"></div>
      <div class="h-3 w-full animate-pulse rounded bg-white/6"></div>
      <div class="h-3 w-5/6 animate-pulse rounded bg-white/6"></div>
    </div>
    <p class="sr-only" role="status">Loading this version</p>
  {:else if preview.status === "failed"}
    <p class="text-sm text-red-300" role="alert">
      This version could not be shown: {preview.message}
    </p>
  {:else if summary}
    <div class="min-w-0 space-y-2">
      <p class="nk-label text-white/50">{typeLabel}</p>
      <p class="nk-title text-lg wrap-break-word">{title}</p>
      {#if summary.excerpt}
        <p
          class="line-clamp-5 text-sm leading-relaxed wrap-break-word whitespace-pre-line text-white/62"
        >
          {summary.excerpt}
        </p>
      {/if}
    </div>
    <ul class="flex flex-wrap gap-1.5" aria-label="What this version holds">
      {#each facts as fact (fact)}
        <li
          class="rounded-full bg-(--nk-surface-raised) px-2.5 py-1 text-xs text-white/62"
        >
          {fact}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="text-sm text-white/50">No preview is available for this item.</p>
  {/if}

  {#if fileNote}
    <p
      class="rounded-lg border border-white/10 bg-white/4 p-2.5 text-xs text-white/70"
    >
      {fileNote}
    </p>
  {/if}
</section>
