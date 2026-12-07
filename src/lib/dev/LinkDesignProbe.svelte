<script lang="ts">
  import LinkGlow from "$lib/components/links/LinkGlow.svelte";
  import LinkPlate from "$lib/components/links/LinkPlate.svelte";
  import LinkCapture from "$lib/components/MemoryDetail/LinkCapture.svelte";
  import { linkView } from "$lib/links/view";
  import type { LinkMemory } from "$lib/types/links";
  import type { Memory } from "$lib/types";
  let {
    link,
    memory,
    onCapture,
    sourceFor,
  }: {
    link: LinkMemory;
    memory: Memory;
    onCapture: () => void;
    sourceFor: (hash: string) => string | undefined;
  } = $props();
  const view = $derived(linkView(memory, link));
</script>

<div class="mx-auto max-w-5xl space-y-8">
  <div class="mx-auto max-w-80" data-proof-card>
    <LinkPlate link={view} variant="standard" />
  </div>
  <LinkGlow link={view}>
    {#snippet captures()}<LinkCapture
        {link}
        {onCapture}
        {sourceFor}
      />{/snippet}
  </LinkGlow>
</div>
