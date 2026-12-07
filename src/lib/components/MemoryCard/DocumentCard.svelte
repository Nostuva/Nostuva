<script lang="ts">
  import { createCardPoster } from "$lib/runes/cardThumbnail.svelte";
  import { createViewportWindow } from "$lib/runes/viewportWindow.svelte";
  import { prefetchPdf } from "$lib/utils";
  import { HOVER_DWELL_MS, createDwell } from "$lib/utils/pdfPrefetchBudget";
  import { isSealed } from "$lib/utils/sealedAttachment";
  import type { CardProps } from "./registry";
  import DocumentMemory from "../cards/DocumentMemory.svelte";
  import { documentInfo, documentMeta } from "./documentProps";

  let { memory, variant = "compact" }: CardProps = $props();

  const info = $derived(documentInfo(memory));
  const posterExpected = $derived(
    info.mimeType === "application/pdf" && !isSealed(memory.attachments?.[0]),
  );
  const viewport = createViewportWindow();
  const thumbnail = createCardPoster(() => ({
    memoryId: memory.id,
    attachment: isSealed(memory.attachments?.[0])
      ? undefined
      : memory.attachments?.[0],
    kind: info.mimeType === "application/pdf" ? "pdf" : undefined,
  }));

  function prefetch() {
    if (info.mimeType !== "application/pdf") return;
    const attachment = memory.attachments?.[0];
    if (isSealed(attachment)) return;
    if (attachment?.id) prefetchPdf(attachment.id, info.size);
  }

  const dwell = createDwell(HOVER_DWELL_MS, prefetch);

  function leave(event: PointerEvent) {
    const target = event.relatedTarget;
    if (target instanceof Node && event.currentTarget instanceof Node) {
      if (event.currentTarget.contains(target)) return;
    }
    dwell.cancel();
  }

  $effect(() => dwell.cancel);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="contents"
  onpointerover={dwell.start}
  onpointerout={leave}
  {@attach thumbnail.attach}
  {@attach viewport.attach}
>
  <DocumentMemory
    {variant}
    title={info.name}
    meta={documentMeta(info)}
    page={viewport.near ? thumbnail.url : undefined}
    reservePage={posterExpected}
  />
</div>
