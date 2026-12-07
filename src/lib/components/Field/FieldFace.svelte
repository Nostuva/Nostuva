<script lang="ts">
  import { cardThumbnails } from "$lib/utils/cardThumbnails";
  import { isSealed } from "$lib/utils/sealedAttachment";
  import type { Memory } from "$types";
  import { documentInfo, documentMeta } from "../MemoryCard/documentProps";
  import { mediaRatio } from "../MemoryCard/mediaProps";
  import NoteCard from "../MemoryCard/NoteCard.svelte";
  import { cardRenderers } from "../MemoryCard/registry";
  import DocumentMemory from "../cards/DocumentMemory.svelte";
  import MemoryShell from "../cards/MemoryShell.svelte";
  import PhotoMemory from "../cards/PhotoMemory.svelte";
  import VideoMemory from "../cards/VideoMemory.svelte";
  import {
    FIELD_THUMBNAIL_WIDTH,
    fieldThumbnail,
    peekFieldThumbnail,
  } from "./thumbnails";
  import { isFieldThumbnailBroken } from "./broken";

  let {
    memory,
    onready,
    onfail,
  }: {
    memory: Memory;
    onready?: (id: string) => void;
    onfail?: (id: string) => void;
  } = $props();

  const primary = $derived(memory.attachments?.[0]);
  const openFile = $derived(
    primary && !isSealed(primary) ? primary : undefined,
  );
  const ratio = $derived(mediaRatio(memory));
  const Card = $derived(cardRenderers[memory.type] ?? NoteCard);
  const info = $derived(documentInfo(memory));
  const width = FIELD_THUMBNAIL_WIDTH;

  let photo = $state<string>();
  let poster = $state<string>();

  $effect(() => {
    const file = memory.type === "image" ? openFile : undefined;
    if (!file) return;
    if (isFieldThumbnailBroken(file.id)) {
      onfail?.(memory.id);
      return;
    }
    const cached = peekFieldThumbnail(file.id, width);
    if (cached) {
      photo = cached;
      onready?.(memory.id);
      return;
    }
    let alive = true;
    void fieldThumbnail(file.id, width).then(url => {
      if (!alive) return;
      if (url) {
        photo = url;
        onready?.(memory.id);
      } else onfail?.(memory.id);
    });
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    const kind =
      memory.type === "video"
        ? "video"
        : info.mimeType === "application/pdf" && memory.type === "document"
          ? "pdf"
          : undefined;
    if (!kind || !openFile) return;
    const job = cardThumbnails.request(
      openFile.id,
      kind,
      () => FIELD_THUMBNAIL_WIDTH,
    );
    let alive = true;
    void job.url.then(url => {
      if (alive && url) poster = url;
    });
    return () => {
      alive = false;
      job.cancel();
    };
  });
</script>

{#if memory.type === "image"}
  {#if photo}
    <PhotoMemory
      variant="compact"
      src={photo}
      alt={memory.title || "Image"}
      title={memory.title}
      {ratio}
    />
  {:else}
    <MemoryShell variant="compact" flush>
      <div
        class="flex items-center justify-center text-white/50"
        style:aspect-ratio={ratio}
      ></div>
    </MemoryShell>
  {/if}
{:else if memory.type === "video"}
  <VideoMemory variant="compact" {poster} title={memory.title ?? ""} {ratio} />
{:else if memory.type === "document"}
  <DocumentMemory
    variant="compact"
    title={info.name}
    meta={documentMeta(info)}
    page={poster}
  />
{:else}
  <Card {memory} variant="compact" />
{/if}
