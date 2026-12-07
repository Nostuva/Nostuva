<script lang="ts">
  import { onMount } from "svelte";
  import { invalidate } from "$app/navigation";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { error as logError } from "@tauri-apps/plugin-log";
  import {
    sessionOpenAutomaticSpace,
    sessionAutomaticSpaceReview,
    sessionKeepAutomaticMember,
    sessionMoveOut,
    type ProtectedAutomaticReview,
  } from "$lib/commands/protectedSpaces";

  let {
    spaceId,
    epoch,
    revision,
  }: { spaceId: string; epoch: number; revision: unknown } = $props();
  let review = $state<ProtectedAutomaticReview | null>(null);
  let opened = $state(false);
  let pending = $state<string | null>(null);
  let failure = $state(false);
  let queryFailed = $state(false);
  let retryChoice = $state<{ id: string; keep: boolean } | null>(null);
  let disposed = false;
  let seen: unknown;

  onMount(() => {
    void open();
    return () => {
      disposed = true;
    };
  });

  $effect(() => {
    const current = revision;
    if (!opened || current === seen) return;
    seen = current;
    void refresh();
  });

  async function open() {
    failure = false;
    queryFailed = false;
    try {
      const next = await sessionOpenAutomaticSpace(spaceId, epoch);
      if (disposed) return;
      review = next;
      seen = revision;
      opened = true;
      if (next.joined.length)
        await Promise.all([
          invalidate("vault:space"),
          invalidate("memories:list"),
          invalidate("spaces:list"),
        ]);
    } catch (error) {
      if (!disposed) {
        failure = true;
        queryFailed =
          errorDetails(error) === "Couldn't read the protected search";
      }
      void logError(
        `Protected automatic space stage=open: ${errorDetails(error)}`,
      );
    }
  }

  async function refresh() {
    try {
      const next = await sessionAutomaticSpaceReview(spaceId, epoch);
      if (!disposed) {
        review = next;
        if (!retryChoice) failure = false;
      }
    } catch (error) {
      if (!disposed) {
        failure = true;
        queryFailed =
          errorDetails(error) === "Couldn't read the protected search";
      }
      void logError(
        `Protected automatic space stage=review: ${errorDetails(error)}`,
      );
    }
  }

  async function answer(id: string, keep: boolean) {
    if (pending) return;
    pending = id;
    retryChoice = null;
    failure = false;
    try {
      if (keep) await sessionKeepAutomaticMember(spaceId, epoch, id);
      else await sessionMoveOut(spaceId, epoch, [id]);
      await refresh();
      if (!keep)
        await Promise.all([
          invalidate("vault:space"),
          invalidate("memories:list"),
          invalidate("spaces:list"),
        ]);
    } catch (error) {
      if (!disposed) {
        failure = true;
        retryChoice = { id, keep };
      }
      void logError(
        `Protected automatic space stage=${keep ? "keep" : "unlink"}: ${errorDetails(error)}`,
      );
    } finally {
      if (!disposed) pending = null;
    }
  }
</script>

{#if review?.mismatches.length}
  <section
    aria-label="Memories no longer matching"
    data-field-quiet
    class="mt-5 border-y border-white/8 py-4"
  >
    <p class="text-sm text-white/80">
      Some memories no longer match this space.
    </p>
    <p class="mt-1 max-w-prose text-xs leading-relaxed text-white/55">
      Keep them here, or unlink them to move them back to the library.
    </p>
    <ul class="mt-3 divide-y divide-white/6">
      {#each review.mismatches as memory (memory.memory_id)}
        <li
          class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 py-1"
        >
          <a
            class="min-w-0 flex-1 text-sm break-words text-white/75 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-(--nk-cyan)"
            href={`/vault/${spaceId}/${memory.memory_id}`}>{memory.title}</a
          >
          <div class="flex shrink-0 gap-1">
            <button
              type="button"
              disabled={!!pending}
              onclick={() => void answer(memory.memory_id, true)}
              class="min-h-11 px-3 text-sm text-white/65 hover:text-white focus-visible:outline-2 focus-visible:outline-(--nk-cyan) disabled:opacity-45"
              >Keep</button
            >
            <button
              type="button"
              disabled={!!pending}
              onclick={() => void answer(memory.memory_id, false)}
              class="min-h-11 px-3 text-sm text-(--nk-cyan) hover:text-white focus-visible:outline-2 focus-visible:outline-(--nk-cyan) disabled:opacity-45"
              >Unlink</button
            >
          </div>
        </li>
      {/each}
    </ul>
  </section>
{/if}
{#if failure}
  <p role="status" class="mt-3 text-xs text-white/65">
    {retryChoice
      ? retryChoice.keep
        ? "Couldn't keep this memory. Your choice wasn't saved."
        : "Couldn't unlink this memory. Your choice wasn't saved."
      : queryFailed
        ? "Couldn't read this space's saved search. Your memories are still here."
        : "Couldn't check this space."}
    <button
      type="button"
      class="min-h-11 px-2 text-(--nk-cyan) focus-visible:outline-2 focus-visible:outline-(--nk-cyan)"
      onclick={() => {
        if (retryChoice) void answer(retryChoice.id, retryChoice.keep);
        else void (opened ? refresh() : open());
      }}>Try again</button
    >
  </p>
{/if}
