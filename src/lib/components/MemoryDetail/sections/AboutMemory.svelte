<script lang="ts">
  import { type as platform } from "@tauri-apps/plugin-os";
  import { memoryStore } from "$lib/memoryStore";
  import { PROTECTED_DECISIONS } from "$lib/memoryStore/decisions";
  import { openExternalUrl } from "$lib/utils/externalLinks";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { stillRestoring } from "$lib/runes/restoring.svelte";
  import { notice } from "$runes";
  import { notifySaveCopyFailure } from "$lib/activity/copyNotice";
  import Icon from "$lib/components/Icon.svelte";
  import { copy, download, externalLink, folder, share } from "$icons";
  import { formatBytes } from "$lib/components/MemoryCard/documentProps";
  import type { Memory } from "$lib/types/memories";
  import FactRow from "./FactRow.svelte";
  import MediaFileDetails from "./MediaFileDetails.svelte";
  import MemoryDateRow from "./MemoryDateRow.svelte";
  import {
    detailDate,
    detailDateTime,
    fileFacts,
    fileFormat,
    linkAddress,
    linkSite,
    mediaLength,
    mediaSize,
    type PlaybackFacts,
  } from "./infoMetadata";

  let {
    memory,
    playback,
    text,
  }: { memory: Memory; playback?: PlaybackFacts; text: string | null } =
    $props();
  const store = memoryStore();
  const os = platform();
  const isDesktop = os !== "android" && os !== "ios";
  const shareAvailable = os === "ios" || os === "android" || os === "macos";
  const isMedia = $derived(memory.type === "image" || memory.type === "video");
  const isVoice = $derived(memory.type === "voice");
  const isLink = $derived(memory.type === "link");
  const video = $derived(memory.type === "video");
  const label = $derived(
    video
      ? "video"
      : isMedia
        ? "photo"
        : isVoice
          ? "recording"
          : isLink
            ? "link"
            : "file",
  );
  const attachment = $derived(memory.attachments?.[0]);
  const dimensions = $derived(mediaSize(memory, playback));
  const length = $derived(mediaLength(memory, playback));
  const source = $derived(
    memory.voice?.source ??
      (playback?.memoryId === memory.id ? playback.voiceSource : undefined),
  );
  const codec = $derived(
    memory.voice?.codec ??
      (playback?.memoryId === memory.id ? playback.voiceCodec : undefined),
  );
  const address = $derived(linkAddress(memory));
  let busy = $state(false);

  async function perform(label: string, action: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await action();
    } catch (failure) {
      notice.error(label, store.sealed ? undefined : errorDetails(failure));
    } finally {
      busy = false;
    }
  }

  async function save(attachmentId: string) {
    if (busy || !store.allows("saveCopy")) return;
    busy = true;
    try {
      if (await store.files.saveCopy(attachmentId)) notice.silent("Copy saved");
    } catch (failure) {
      notifySaveCopyFailure(failure, store.sealed);
    } finally {
      busy = false;
    }
  }

  function copyText(value: string) {
    return perform("Couldn't copy text", async () => {
      await writeText(value);
      notice.silent("Copied");
    });
  }
</script>

<section class="detail-section" aria-label={`About this ${label}`}>
  <h2>About this {label}</h2>
  {#if isMedia}
    <MemoryDateRow {memory} label={video ? "Recorded" : "Taken"} />
    <dl>
      {#if video}<FactRow label="Length" value={length ?? "—"} />{/if}
      <FactRow
        label="Size"
        value={dimensions
          ? video
            ? dimensions.dimensions
            : `${dimensions.dimensions} · ${dimensions.megapixels} MP`
          : "—"}
      />
      <FactRow label="File" value={fileFacts(attachment)} />
      <FactRow label="Name" value={attachment?.original_name || "—"} />
      {#if !video && memory.colors?.length}
        <FactRow label="Colours">
          <span class="inline-flex flex-wrap justify-end gap-1.5">
            {#each memory.colors.slice(0, 5) as color}
              <i
                title={color.hex}
                aria-label={color.hex}
                class="size-[18px] rounded-full border border-white/12"
                style:background={color.hex}
              ></i>
            {/each}
          </span>
        </FactRow>
      {/if}
    </dl>
    {#if !video && text && store.allows("copyText")}
      <div class="detail-rule py-2.5">
        <p class="text-[13.5px] text-white/50">Text in the picture</p>
        <div class="mt-1 rounded-xl bg-white/[0.035] px-3.5 pt-3 pb-1.5">
          <p
            class="line-clamp-4 font-serif text-[15px] leading-relaxed text-(--nk-paper)/85 italic"
          >
            “{text}”
          </p>
          <div class="mt-2 flex items-center justify-between gap-3">
            <span class="detail-note">Read on this device</span>
            <button
              type="button"
              class="detail-link"
              disabled={busy}
              onclick={() => copyText(text ?? "")}
              ><Icon icon={copy} class="size-4" />Copy</button
            >
          </div>
        </div>
      </div>
    {/if}
    {#if attachment && !stillRestoring(attachment.id)}
      <MediaFileDetails
        memoryId={memory.id}
        attachmentId={attachment.id}
        {video}
      />
    {/if}
  {:else if isVoice}
    <dl>
      <FactRow label="Recorded" value={detailDateTime(memory.created_at)} />
      <FactRow label="Length" value={length ?? "—"} />
      <FactRow
        label="From"
        value={source === "microphone"
          ? "Microphone"
          : source === "system"
            ? "System audio"
            : "—"}
      />
      <FactRow
        label="File"
        value={fileFacts(
          attachment,
          codec?.toUpperCase() ?? fileFormat(attachment),
        )}
      />
    </dl>
  {:else if isLink}
    <dl>
      <FactRow label="Address" value={address || "—"} />
      <FactRow label="Site" value={linkSite(memory) || "—"} />
      <FactRow label="Saved" value={detailDateTime(memory.created_at)} />
    </dl>
  {:else}
    <dl>
      <FactRow label="Name" value={attachment?.original_name || "—"} />
      <FactRow label="Kind" value={fileFormat(attachment)} />
      <FactRow
        label="Size"
        value={attachment ? formatBytes(attachment.byte_size) : "—"}
      />
      <FactRow label="Added" value={detailDate(memory.created_at)} />
    </dl>
  {/if}

  {#if isLink && address}
    <div class="detail-actions">
      <button
        type="button"
        class="detail-ghost"
        disabled={busy}
        onclick={() =>
          perform("Couldn't open the address", () => openExternalUrl(address))}
        ><Icon icon={externalLink} class="size-4" />Open in browser</button
      >
      {#if store.allows("copyText")}<button
          type="button"
          class="detail-ghost"
          disabled={busy}
          onclick={() => copyText(address)}
          ><Icon icon={copy} class="size-4" />Copy address</button
        >{/if}
    </div>
  {:else if attachment}
    {@const id = attachment.id}
    {@const disabled = busy || stillRestoring(id)}
    <div class="detail-actions">
      {#if !isMedia && !isVoice}
        {#if store.allows("openFileOutside")}<button
            type="button"
            class="detail-ghost"
            {disabled}
            onclick={() =>
              perform("No app opened the file", () =>
                store.files.openOutside(id),
              )}
            ><Icon icon={externalLink} class="size-4" />Open in another app</button
          >{/if}
        {#if isDesktop && store.allows("revealFile")}<button
            type="button"
            class="detail-ghost"
            {disabled}
            onclick={() =>
              perform("Couldn't show the file", () => store.files.reveal(id))}
            ><Icon icon={folder} class="size-4" />Show in folder</button
          >{/if}
      {/if}
      {#if store.allows("saveCopy")}<button
          type="button"
          class="detail-ghost"
          {disabled}
          onclick={() => save(id)}
          ><Icon icon={download} class="size-4" />Save a copy</button
        >{/if}
      {#if isMedia && shareAvailable && store.allows("shareFile")}
        <button
          type="button"
          class="detail-ghost"
          {disabled}
          onclick={() =>
            perform("Couldn't share the file", () => store.files.share(id))}
          ><Icon icon={share} class="size-4" />Share</button
        >
      {/if}
    </div>
    {#if isMedia && shareAvailable && !store.allows("shareFile")}<p
        class="detail-note py-2"
      >
        {PROTECTED_DECISIONS.shareFile.reason}
      </p>{/if}
  {/if}
</section>
