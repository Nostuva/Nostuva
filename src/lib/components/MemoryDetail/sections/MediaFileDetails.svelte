<script lang="ts">
  import { tick } from "svelte";
  import { invalidate } from "$app/navigation";
  import { memoryStore } from "$lib/memoryStore";
  import { PROTECTED_DECISIONS } from "$lib/memoryStore/decisions";
  import type { MediaMetadata } from "$lib/commands/mediaDetails";
  import Icon from "$lib/components/Icon.svelte";
  import { chevronDown, trash } from "$icons";
  import { notice } from "$runes";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { formatDate } from "$lib/utils/formatDate";
  import FactRow from "./FactRow.svelte";

  let {
    memoryId,
    attachmentId,
    video,
  }: { memoryId: string; attachmentId: string; video: boolean } = $props();
  const store = memoryStore();
  const kind = $derived(video ? "video" : "photo");
  const bodyId = $props.id();
  let open = $state(false);
  let metadata = $state<MediaMetadata>();
  let error = $state("");
  let working = $state(false);
  let confirming = $state(false);
  let alsoFromCopies = $state(false);
  let cancelButton = $state<HTMLButtonElement>();
  let removeButton = $state<HTMLButtonElement>();
  let foldButton = $state<HTMLButtonElement>();

  const fields = $derived([
    { label: "Camera", value: metadata?.camera },
    ...(video
      ? [
          { label: "Video", value: metadata?.video },
          { label: "Sound", value: metadata?.sound },
        ]
      : [
          { label: "Lens", value: metadata?.lens },
          { label: "Exposure", value: metadata?.exposure },
        ]),
    { label: "Place", value: metadata?.place },
    { label: "Colour profile", value: metadata?.profile },
  ]);

  $effect(() => {
    if (!open || !store.allows("mediaDetails")) return;
    const id = attachmentId;
    let current = true;
    metadata = undefined;
    error = "";
    void store.files.mediaDetails(id).then(
      value => {
        if (current) metadata = value;
      },
      failure => {
        if (current)
          error = store.sealed
            ? "Couldn't read the protected file details."
            : errorDetails(failure);
      },
    );
    return () => {
      current = false;
    };
  });

  async function confirm() {
    confirming = true;
    alsoFromCopies = false;
    error = "";
    await tick();
    cancelButton?.focus();
  }

  async function cancel() {
    confirming = false;
    error = "";
    await tick();
    removeButton?.focus();
  }

  async function remove() {
    if (!store.allows("removeMetadata") || working) return;
    working = true;
    error = "";
    try {
      const changed = await store.files.removeMetadata(
        memoryId,
        attachmentId,
        alsoFromCopies,
      );
      confirming = false;
      if (changed) {
        await Promise.all([
          store.refresh(memoryId),
          invalidate("memories:list"),
        ]);
        notice.silent("Metadata removed");
      }
      await tick();
      foldButton?.focus();
    } catch (failure) {
      error = errorDetails(failure);
    } finally {
      working = false;
    }
  }
</script>

<button
  type="button"
  class="detail-row w-full cursor-pointer text-left"
  aria-expanded={open}
  aria-controls={bodyId}
  bind:this={foldButton}
  disabled={working}
  onclick={() => {
    open = !open;
    confirming = false;
  }}
  >Camera and file details <Icon
    icon={chevronDown}
    class={`size-[18px] text-white/50 motion-safe:transition-transform ${open ? "rotate-180" : ""}`}
  /></button
>
<div id={bodyId} hidden={!open}>
  {#if open}
    {#if metadata}
      {#if fields.some(field => field.value)}
        <dl class="my-1 mb-2.5 border-l border-white/7 pl-3">
          {#each fields as field (field.label)}
            {#if field.value}<FactRow
                label={field.label}
                value={field.value}
              />{/if}
          {/each}
        </dl>
      {/if}
      {#if !metadata.embedded && !metadata.removal_reason}
        <p class="detail-note py-2">
          No camera, place or other embedded data in this file.
        </p>
      {:else if !store.allows("removeMetadata")}
        <p class="detail-note py-2">
          {PROTECTED_DECISIONS.removeMetadata.reason}
        </p>
      {:else if metadata.removal_reason}
        <p class="detail-note py-2">{metadata.removal_reason}</p>
      {:else if confirming}
        <div class="detail-confirm" role="group" aria-label="Remove metadata">
          <p>
            Removes camera, place and every other embedded detail from the
            stored {kind}. This can't be undone, and your other devices get the
            cleaned file. The memory keeps its date.
          </p>
          {#if metadata.held_by_copy}
            {@const held = metadata.held_by_copy}
            <p class="mt-2">
              A safety copy from {formatDate(held.from, { year: "always" })} still
              has the original{metadata.place ? " with its location" : ""} until
              {formatDate(held.until, { year: "always" })}.
            </p>
            <label class="mt-2 flex items-start gap-2">
              <input
                type="checkbox"
                class="mt-1"
                bind:checked={alsoFromCopies}
                disabled={working}
              />
              <span
                >Remove it from safety copies too. Restoring that copy then
                brings this {kind} back without its original.</span
              >
            </label>
          {/if}
          <div class="mt-2.5 flex flex-wrap justify-end gap-2">
            <button
              type="button"
              class="detail-ghost"
              bind:this={cancelButton}
              disabled={working}
              onclick={cancel}>Cancel</button
            >
            <button
              type="button"
              class="detail-remove"
              disabled={working}
              onclick={remove}
              >{working ? "Removing…" : "Remove metadata"}</button
            >
          </div>
        </div>
      {:else}
        <button
          type="button"
          class="detail-danger"
          bind:this={removeButton}
          onclick={confirm}
        >
          <Icon icon={trash} class="size-4" />Remove metadata from this {kind}
        </button>
      {/if}
    {:else if !error}
      <p class="detail-note py-2" role="status">Reading the original…</p>
    {/if}
    {#if error}<p class="py-2 text-xs text-red-300" role="alert">
        {error}
      </p>{/if}
  {/if}
</div>
