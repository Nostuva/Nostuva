<script lang="ts">
  import { tick } from "svelte";
  import { goto } from "$app/navigation";
  import { error } from "@tauri-apps/plugin-log";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import SpacesSection from "$lib/components/Spaces/SpacesSection.svelte";
  import { Icon, Switch } from "$components";
  import { trash, bookmark } from "$icons";
  import { memoryStore } from "$lib/memoryStore";
  import ProtectedPlacement from "$lib/components/Protected/ProtectedPlacement.svelte";
  import { trashCopy } from "$lib/trash/copy";
  import { notice } from "$lib/runes/activity.svelte";
  import type { Memory } from "$lib/types/memories";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import type { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";
  import type { AutoTag } from "$lib/db/tags";
  import type { TodoMeta } from "$lib/db/todos";
  import MemoryDetailsSection from "./sections/MemoryDetailsSection.svelte";
  import CounterConfigSection from "./sections/CounterConfigSection.svelte";
  import MemoryInfoHeader from "./sections/MemoryInfoHeader.svelte";
  import AboutMemory from "./sections/AboutMemory.svelte";
  import DeviceSwitch from "./sections/DeviceSwitch.svelte";
  import ImageAnalysis from "./sections/ImageAnalysis.svelte";
  import CloudDescription from "./sections/CloudDescription.svelte";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { toggleById } from "$lib/settings/registry";
  import { counterFacts } from "./sections/counterFacts";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import {
    detailDate,
    fileFormat,
    linkSite,
    mediaLength,
    mediaSize,
    memoryDate,
    type PlaybackFacts,
  } from "./sections/infoMetadata";
  import { formatBytes } from "$lib/components/MemoryCard/documentProps";
  import { readerInfo } from "./readerInfo.svelte";
  import { readsPdfInline } from "$lib/pdf/isPdfReader";

  interface Props {
    open: boolean;
    memory: Memory;
    tags: string[];
    autoTags: AutoTag[];
    todoMeta: TodoMeta | null;
    counterMeta?: CounterMeta | null;
    counterEntries: CounterEntry[];
    playback?: PlaybackFacts;
    persistence?: MemoryPersistenceController;
    onClose: () => void;
  }
  let {
    open,
    memory,
    tags,
    autoTags,
    todoMeta,
    counterMeta = null,
    counterEntries,
    playback,
    persistence,
    onClose,
  }: Props = $props();
  const store = memoryStore();
  const pdfReader = $derived(readsPdfInline(memory));
  let text = $state<{ memoryId: string; value: string | null }>();
  const isImage = $derived(memory.type === "image");
  const isVideo = $derived(memory.type === "video");
  const lights = $derived(
    toggleById(isVideo ? SETTING_IDS.videoLights : SETTING_IDS.imageLights),
  );
  const copies = toggleById(SETTING_IDS.cleanCopies);
  const pinLabel = $props.id();
  const today = liveToday(() => counterMeta?.timezone ?? null);
  const factsLine = $derived.by(() => {
    if (counterMeta) {
      if (counterMeta.kind === "increase_manual") {
        const record = counterFacts(counterMeta, counterEntries, today.value);
        return record.kind === "increase_manual"
          ? `Times · ${record.today} today`
          : "Times";
      }
      if (counterMeta.kind === "increase_auto")
        return `Since ${detailDate(counterMeta.start_date)}`;
      return counterMeta.target_date
        ? `Until ${detailDate(counterMeta.target_date)}`
        : "Countdown";
    }
    const day = detailDate(memoryDate(memory));
    const format = fileFormat(memory.attachments?.[0]);
    const length = mediaLength(memory, playback);
    if (isImage)
      return [day, format, mediaSize(memory, playback)?.dimensions]
        .filter(Boolean)
        .join(" · ");
    if (isVideo) return [day, format, length].filter(Boolean).join(" · ");
    if (memory.type === "voice")
      return [day, "Voice", length].filter(Boolean).join(" · ");
    if (memory.type === "link")
      return [day, "Link", linkSite(memory)].filter(Boolean).join(" · ");
    if (pdfReader) {
      const pages =
        readerInfo.memoryId === memory.id ? readerInfo.pages?.() : undefined;
      return [
        day,
        "PDF",
        pages ? `${pages} ${pages === 1 ? "page" : "pages"}` : undefined,
      ]
        .filter(Boolean)
        .join(" · ");
    }
    const bytes = memory.attachments?.[0]?.byte_size;
    return [day, format, bytes != null ? formatBytes(bytes) : undefined]
      .filter(Boolean)
      .join(" · ");
  });
  let isPinned = $derived(!!memory.is_pinned);
  let showDeleteConfirm = $state(false);
  let deleteConfirm = $state<HTMLDivElement>();
  let deleteButton = $state<HTMLButtonElement>();
  let isDeleting = $state(false);
  let deleteError = $state("");
  let isPinning = $state(false);

  async function handleTogglePin() {
    if (isPinning) return;
    isPinning = true;
    try {
      await store.setPinned(memory.id, !isPinned);
    } catch (e) {
      error(`Failed to toggle pin for [${memory.id}]: ${String(e)}`);
      notice.error("Couldn't update the pin");
    } finally {
      isPinning = false;
    }
  }

  async function askToDelete() {
    showDeleteConfirm = true;
    await tick();
    deleteConfirm?.scrollIntoView({ block: "nearest", behavior: "instant" });
    deleteConfirm?.querySelector<HTMLButtonElement>("button")?.focus({
      preventScroll: true,
    });
  }

  async function cancelDelete() {
    showDeleteConfirm = false;
    deleteError = "";
    await tick();
    deleteButton?.focus();
  }

  async function handleDelete() {
    if (isDeleting) return;
    isDeleting = true;
    deleteError = "";
    try {
      await persistence?.flushNow();
      persistence?.discardPendingChanges();
      await store.trash(memory.id);
      onClose();
      await goto(store.home);
    } catch (e) {
      deleteError = trashCopy.moveToTrash.bulkError(1);
      error(`Failed to delete memory [${memory.id}]: ${String(e)}`);
      isDeleting = false;
    }
  }

  function handleClose() {
    showDeleteConfirm = false;
    deleteError = "";
    onClose();
  }
</script>

<BottomSheet
  {open}
  onClose={handleClose}
  variant="archive"
  opaque
  maxHeight="86dvh"
  compactHeader
  floatingPanelTopInset={pdfReader
    ? "var(--pdf-floating-panel-top-inset)"
    : undefined}
>
  <div class="memory-info">
    <MemoryInfoHeader {memory} facts={factsLine} {persistence} />
    {#if memory.type === "counter" && counterMeta}
      <CounterConfigSection
        memoryId={memory.id}
        {counterMeta}
        entries={counterEntries}
        note={memory.body}
        onnote={persistence
          ? note => persistence.schedulePatch({ body: note ?? "" })
          : undefined}
      />
    {:else}
      {#if pdfReader && readerInfo.memoryId === memory.id}
        {@render readerInfo.section?.()}
      {:else}
        <AboutMemory
          {memory}
          {playback}
          text={text?.memoryId === memory.id ? text.value : null}
        />
      {/if}
      {#if isImage || isVideo}
        <section class="detail-section" aria-label="On this device">
          <h2>On this device</h2>
          <DeviceSwitch
            label={lights.label}
            note={isVideo
              ? "The light that follows the picture, for every video."
              : "The glow around the picture, for every image."}
            checked={lights.get()}
            onchange={() => lights.set(!lights.get())}
          />
          <DeviceSwitch
            label={copies.label}
            note="Save a copy and Share send photos and videos without camera or place data."
            checked={copies.get()}
            onchange={() => copies.set(!copies.get())}
          />
        </section>
      {/if}
      {#if isImage && store.allows("analysis")}
        {#key memory.id}
          <ImageAnalysis
            memoryId={memory.id}
            onText={(memoryId, value) => (text = { memoryId, value })}
          />
        {/key}
      {:else if store.allows("analysis")}
        {#key memory.id}
          <CloudDescription memoryId={memory.id} standalone />
        {/key}
      {/if}
      <MemoryDetailsSection
        {memory}
        {tags}
        {autoTags}
        {todoMeta}
        {persistence}
      />
    {/if}
    {#if persistence?.lastError}
      <p class="save-state" role="alert">
        Couldn't save your changes. <button
          type="button"
          onclick={() => persistence?.flushNow()}>Try again</button
        >
      </p>
    {:else if persistence?.isDirty || persistence?.isSaving}
      <p class="save-state" role="status">Saving changes…</p>
    {/if}
    <div class="detail-section spaces-section">
      {#if store.allows("spaces")}
        <SpacesSection memoryId={memory.id} variant="details" />
      {:else}
        <ProtectedPlacement
          memoryId={memory.id}
          beforeMove={async () => {
            await persistence?.flushNow();
            if (persistence?.isDirty) throw new Error("unsaved changes");
          }}
        />
      {/if}
    </div>
    <footer class="mt-[26px] border-t border-white/7 px-5 pt-1.5">
      {#if deleteError}<p class="delete-error" role="alert">
          {deleteError}
        </p>{/if}
      {#if showDeleteConfirm}
        <div class="detail-confirm" bind:this={deleteConfirm}>
          <p>{trashCopy.moveToTrash.infoSheetLine}</p>
          <div class="mt-2.5 flex flex-wrap gap-2">
            <button
              type="button"
              class="detail-ghost"
              onclick={cancelDelete}
              disabled={isDeleting}>Cancel</button
            >
            <button
              type="button"
              class="detail-danger"
              onclick={handleDelete}
              disabled={isDeleting}
              ><Icon icon={trash} class="size-4" />{isDeleting
                ? trashCopy.moveToTrash.busy
                : trashCopy.moveToTrash.confirm}</button
            >
          </div>
        </div>
      {/if}
      <div class="footer-actions">
        <button
          type="button"
          class="detail-danger"
          bind:this={deleteButton}
          onclick={askToDelete}
          disabled={isDeleting || showDeleteConfirm}
          ><Icon icon={trash} class="size-4" />Delete</button
        >
        <div
          class="flex min-h-11 items-center gap-2.5 text-[13.5px] text-white/62"
        >
          <Icon icon={bookmark} class="size-4" /><span id={pinLabel}>Pin</span>
          <Switch
            compact
            checked={isPinned}
            disabled={isPinning}
            labelledby={pinLabel}
            onchange={handleTogglePin}
          />
        </div>
      </div>
    </footer>
  </div>
</BottomSheet>

<style>
  .memory-info {
    padding: 0.25rem 0
      calc(
        0.75rem +
          max(
            0px,
            var(--app-safe-area-bottom, 0px) -
              var(--app-keyboard-inset-height, 0px)
          )
      );
    color: rgb(255 255 255 / 0.9);
    font-size: 0.875rem;
  }
  @media (min-width: 900px) {
    .memory-info {
      padding-top: 0.875rem;
      padding-bottom: 0.75rem;
    }
  }
  .memory-info :global(.detail-section) {
    margin-top: 1.375rem;
    padding-inline: 1.25rem;
  }
  .memory-info :global(.detail-section > h2) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-height: 2rem;
    font-family: var(--font-sans);
    font-size: 0.78125rem;
    font-weight: 500;
    letter-spacing: 0.01em;
    color: rgb(255 255 255 / 0.62);
  }
  .memory-info :global(.detail-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    min-height: 2.75rem;
    border-top: 1px solid rgb(255 255 255 / 0.07);
    font-size: 0.84375rem;
  }
  .memory-info :global(dl > .detail-row:first-child),
  .memory-info :global(.detail-rows > .detail-row:first-child),
  .memory-info :global(.detail-section > h2 + .detail-row) {
    border-top: 0;
  }
  .memory-info :global(.detail-rule),
  .memory-info :global(.detail-row + dl > .detail-row:first-child) {
    border-top: 1px solid rgb(255 255 255 / 0.07);
  }
  .memory-info :global(.detail-note) {
    font-size: 0.75rem;
    font-weight: 400;
    color: rgb(255 255 255 / 0.5);
  }
  .memory-info :global(.detail-text-field) {
    border-bottom: 1px solid rgb(255 255 255 / 0.07);
    caret-color: var(--nk-cyan);
  }
  .memory-info :global(.detail-text-field:focus) {
    border-bottom-color: var(--nk-cyan);
    outline: none;
  }
  .memory-info :global(.detail-text-field::placeholder) {
    color: rgb(255 255 255 / 0.5);
  }
  .memory-info :global(.detail-actions) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem 0 0.125rem;
  }
  .memory-info :global(.detail-ghost),
  .memory-info :global(.detail-link),
  .memory-info :global(.detail-danger),
  .memory-info :global(.detail-remove) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    min-height: 2.25rem;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .memory-info :global(.detail-ghost),
  .memory-info :global(.detail-remove) {
    padding-inline: 0.875rem;
    border-radius: 999px;
  }
  .memory-info :global(.detail-ghost) {
    border: 1px solid rgb(255 255 255 / 0.12);
  }
  .memory-info :global(.detail-ghost:hover) {
    background: rgb(255 255 255 / 0.06);
  }
  .memory-info :global(.detail-link) {
    color: var(--nk-cyan);
  }
  .memory-info :global(.detail-danger),
  .delete-error {
    min-height: 2.75rem;
    color: #fca5a5;
  }
  .memory-info :global(.detail-remove) {
    background: rgb(239 68 68 / 0.16);
    color: #fecaca;
  }
  .memory-info :global(button:disabled) {
    cursor: default;
    opacity: 0.5;
  }
  .memory-info :global(button:focus-visible),
  .memory-info :global(a:focus-visible) {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 3px;
  }
  .memory-info :global(.detail-confirm) {
    margin-block: 0.25rem 0.5rem;
    padding: 0.75rem 0.875rem;
    border-radius: 0.75rem;
    color: rgb(255 255 255 / 0.75);
    background: rgb(239 68 68 / 0.07);
    font-size: 0.8125rem;
  }
  .footer-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  .save-state {
    padding-inline: 1.25rem;
    color: rgb(255 255 255 / 0.62);
    font-size: 0.75rem;
  }
  .save-state button {
    color: var(--nk-cyan);
  }
  @media (pointer: coarse) {
    .memory-info :global(.detail-ghost),
    .memory-info :global(.detail-link),
    .memory-info :global(.detail-remove) {
      min-height: 2.75rem;
    }
  }
</style>
