<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { imagePlaceholder } from "$lib/assets/icons";
  import type { CardProps } from "./registry";
  import MemoryShell from "../cards/MemoryShell.svelte";
  import PhotoMemory from "../cards/PhotoMemory.svelte";
  import { viewTransitionTarget } from "$lib/runes/viewTransitionTarget.svelte";
  import { createViewportWindow } from "$lib/runes/viewportWindow.svelte";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import { attachmentThumbnailUrl } from "$lib/utils/attachmentUrl";
  import { heldAttachmentUrl } from "$lib/utils/sealedAttachment";
  import { createPeakWidth } from "$lib/runes/elementWidth.svelte";
  import {
    derivativeUrl,
    devicePixels,
    hasDerivatives,
  } from "$lib/utils/imageDerivative";
  import {
    externalMediaSource,
    hasStoredThumbnail,
    mediaRatio,
  } from "./mediaProps";

  let { memory, variant = "compact" }: CardProps = $props();

  const viewport = createViewportWindow();
  const cardWidth = createPeakWidth();
  const insideProtectedScope = !!getProtectedScope();
  let thumbnailMissing = $state(false);
  let derivativeFailed = $state(false);

  const primary = $derived(memory.attachments?.[0]);
  const ratio = $derived(mediaRatio(memory));
  const usesCopy = $derived(
    hasDerivatives(primary, insideProtectedScope) && !derivativeFailed,
  );
  const thumbnailExpected = $derived(
    !usesCopy &&
      hasStoredThumbnail(primary, insideProtectedScope) &&
      !thumbnailMissing,
  );
  const external = $derived(primary ? null : externalMediaSource(memory));
  // A copy at least as large as the card's device pixels: cover crops, so both sides count.
  const source = $derived.by(() => {
    if (!primary) return external;
    if (usesCopy) {
      if (!cardWidth.width) return undefined;
      return derivativeUrl(
        primary.id,
        "cover",
        devicePixels(cardWidth.width),
        devicePixels(cardWidth.width / Number(ratio)),
      );
    }
    return thumbnailExpected
      ? attachmentThumbnailUrl(primary.id)
      : heldAttachmentUrl(primary);
  });

  function noticeFailedSource(host: HTMLElement) {
    function handleError(event: Event) {
      if (!(event.target instanceof HTMLImageElement)) return;
      if (usesCopy) derivativeFailed = true;
      else if (thumbnailExpected) thumbnailMissing = true;
    }
    host.addEventListener("error", handleError, true);
    return () => host.removeEventListener("error", handleError, true);
  }
</script>

<div
  class="contents"
  style:--memory-vt={viewTransitionTarget.nameFor(memory.id)}
  {@attach viewport.attach}
  {@attach cardWidth.attach}
  {@attach noticeFailedSource}
>
  {#if primary || external}
    <PhotoMemory
      {variant}
      src={viewport.near ? (source ?? undefined) : undefined}
      alt={memory.title || "Image"}
      title={memory.title}
      {ratio}
    />
  {:else}
    <MemoryShell {variant} flush>
      <div
        class="flex items-center justify-center text-white/50"
        style:aspect-ratio={ratio}
      >
        <Icon icon={imagePlaceholder} class="size-8" />
      </div>
    </MemoryShell>
  {/if}
</div>

<style>
  div :global(img) {
    view-transition-name: var(--memory-vt);
  }
</style>
