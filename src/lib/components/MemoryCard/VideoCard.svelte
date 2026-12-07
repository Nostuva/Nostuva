<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { lock } from "$lib/assets/icons";
  import { createCardPoster } from "$lib/runes/cardThumbnail.svelte";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import { viewTransitionTarget } from "$lib/runes/viewTransitionTarget.svelte";
  import { attachmentUrl } from "$lib/utils/attachmentUrl";
  import { loadProtectedVideoSource } from "$lib/utils/protectedVideoSource";
  import { isSealed } from "$lib/utils/sealedAttachment";
  import MemoryShell from "../cards/MemoryShell.svelte";
  import type { CardProps } from "./registry";
  import VideoMemory from "../cards/VideoMemory.svelte";
  import { externalMediaSource, mediaRatio } from "./mediaProps";

  let { memory, variant = "compact" }: CardProps = $props();

  const scope = getProtectedScope();
  const primary = $derived(memory.attachments?.[0]);
  let protectedSrc = $state<string>();
  const src = $derived(
    scope
      ? protectedSrc
      : primary
        ? attachmentUrl(primary.id)
        : externalMediaSource(memory),
  );
  const ratio = $derived(mediaRatio(memory));
  const sealed = $derived(isSealed(primary));

  $effect(() => {
    const mediaId = primary?.id;
    if (!scope || !mediaId || sealed) return;
    let current = true;
    loadProtectedVideoSource({
      spaceId: scope.spaceId,
      epoch: scope.epoch,
      mediaId,
    })
      .then(source => {
        if (current) protectedSrc = source.src;
      })
      .catch(() => {});
    return () => {
      current = false;
      protectedSrc = undefined;
    };
  });
  const thumbnail = createCardPoster(() => ({
    memoryId: memory.id,
    attachment: sealed ? undefined : primary,
    kind: "video",
  }));
</script>

<div
  class="contents"
  style:--memory-vt={viewTransitionTarget.nameFor(memory.id)}
  {@attach thumbnail.attach}
>
  {#if sealed}
    <MemoryShell {variant} flush>
      <div
        role="img"
        aria-label="This plain video needs repair. Unlock the space containing its protected copy once."
        data-sealed-media
        class="flex w-full items-center justify-center bg-white/4 text-white/55"
        style:aspect-ratio={ratio}
      >
        <Icon icon={lock} class="size-8" />
      </div>
    </MemoryShell>
  {:else}
    <VideoMemory
      {variant}
      src={src ?? undefined}
      poster={thumbnail.url}
      posterMissing={thumbnail.missing}
      media={{
        width: primary?.width,
        height: primary?.height,
        byteSize: primary?.byte_size,
      }}
      title={memory.title ?? ""}
      {ratio}
    />
  {/if}
</div>

<style>
  div :global(figure:not([data-video-visible="true"]) > img),
  div :global(figure[data-video-visible="true"] > video) {
    view-transition-name: var(--memory-vt);
  }
</style>
