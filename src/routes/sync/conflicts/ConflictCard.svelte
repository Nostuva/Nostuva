<script lang="ts">
  import { Icon } from "$components";
  import { lock } from "$icons";
  import {
    choiceOptions,
    conflictHeadline,
    deviceReference,
    resourceLabel,
    summaryTitle,
    type OpenEntry,
  } from "$lib/sync/conflictView";
  import type { ConflictChoice } from "$commands";
  import type { PreviewState } from "$runes";
  import ConflictBranch from "./ConflictBranch.svelte";

  interface Props {
    entry: OpenEntry;
    preview: PreviewState | undefined;
    protectedName: string | null;
    busy: boolean;
    frozen: boolean;
    error: string | null;
    now: number;
    onchoose: (choice: ConflictChoice) => void;
    onlock: () => void;
  }

  let {
    entry,
    preview,
    protectedName,
    busy,
    frozen,
    error,
    now,
    onchoose,
    onlock,
  }: Props = $props();

  const headingId = $derived(`conflict-${entry.conflictId}-heading`);
  const choiceId = $derived(`conflict-${entry.conflictId}-choose`);
  const options = $derived(choiceOptions(entry));
  const previews = $derived(
    preview?.status === "ready" ? preview.preview : null,
  );
  const title = $derived(
    summaryTitle(
      previews?.mine.summary ?? previews?.theirs.summary ?? null,
      resourceLabel(entry),
    ),
  );
  const mineMissing = $derived(previews?.mine.missingFiles ?? 0);
  const theirsMissing = $derived(previews?.theirs.missingFiles ?? 0);
  const cannotChoose = $derived(busy || frozen);

  function missingFor(choice: ConflictChoice): number {
    if (choice === "keep_mine") return mineMissing;
    if (choice === "keep_theirs") return theirsMissing;
    return mineMissing + theirsMissing;
  }

  export function focusHeading() {
    document.getElementById(headingId)?.focus();
  }
</script>

<article
  aria-labelledby={headingId}
  aria-busy={busy}
  class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4 sm:p-6"
  data-testid="conflict-card"
  data-kind={entry.kind}
  data-memory-id={entry.memoryId}
>
  <header
    class="mb-4 flex flex-wrap items-start justify-between gap-x-4 gap-y-2"
  >
    <div class="min-w-0">
      <h2
        id={headingId}
        tabindex="-1"
        class="nk-title scroll-mt-12 text-xl wrap-break-word outline-none focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-(--nk-cyan)"
      >
        {title}
      </h2>
      <p class="mt-1 text-sm text-white/62">{conflictHeadline(entry)}</p>
    </div>
    {#if protectedName}
      <div class="flex items-center gap-2">
        <span
          class="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-white/4 px-2.5 py-1 text-xs text-white/70"
        >
          <Icon icon={lock} class="size-3.5" />
          {protectedName}
        </span>
        <button
          type="button"
          onclick={onlock}
          disabled={busy}
          class="rounded-lg px-2.5 py-1.5 text-xs text-white/62 transition-colors hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:opacity-50"
        >
          Lock again
        </button>
      </div>
    {/if}
  </header>

  <div class="grid gap-3 sm:grid-cols-2">
    <ConflictBranch
      id={`${entry.conflictId}-mine`}
      heading={`Mine, on ${deviceReference(entry.mine.device)}`}
      branch={entry.mine}
      {preview}
      summary={previews?.mine.summary ?? null}
      missingFiles={mineMissing}
      {now}
    />
    <ConflictBranch
      id={`${entry.conflictId}-theirs`}
      heading={`Theirs, from ${deviceReference(entry.theirs.device)}`}
      branch={entry.theirs}
      {preview}
      summary={previews?.theirs.summary ?? null}
      missingFiles={theirsMissing}
      {now}
    />
  </div>

  <div class="mt-5" role="group" aria-labelledby={choiceId}>
    <p id={choiceId} class="mb-3 text-sm font-medium text-white">
      Choose what to keep
    </p>
    <div
      class={[
        "grid gap-3",
        options.length === 3 ? "sm:grid-cols-3" : "sm:grid-cols-2",
      ]}
    >
      {#each options as option (option.choice)}
        {@const describedBy = `${choiceId}-${option.choice}`}
        {@const blocked = missingFor(option.choice) > 0}
        <div class="flex flex-col gap-2">
          <button
            type="button"
            disabled={cannotChoose || blocked}
            aria-describedby={describedBy}
            onclick={() => onchoose(option.choice)}
            data-choice={option.choice}
            class="min-h-11 rounded-xl border border-white/10 bg-white/5 px-4 py-2.5 text-sm font-medium text-white transition-colors hover:border-(--nk-hairline-match) hover:bg-(--nk-surface-hover) focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:cursor-not-allowed disabled:opacity-45"
          >
            {option.label}
          </button>
          <p id={describedBy} class="nk-meta">
            {option.consequence}
            {#if blocked}
              Some files are still missing on this device.
            {/if}
          </p>
        </div>
      {/each}
    </div>
  </div>

  {#if busy}
    <p class="mt-4 text-sm text-white/62" role="status">Saving your choice…</p>
  {/if}
  {#if error}
    <p
      class="mt-4 rounded-lg border border-red-500/20 bg-red-500/5 p-3 text-sm text-red-300"
      role="alert"
    >
      Your choice was not saved: {error}
    </p>
  {/if}
</article>
