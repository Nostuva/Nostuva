<script lang="ts">
  import ProtectedDetailPage from "./ProtectedDetailPage.svelte";
  import ProtectedConflict from "./ProtectedConflict.svelte";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();
</script>

{#key data.detail.card.id}
  {#if data.detail.card.has_conflict}
    <ProtectedConflict
      spaceId={data.spaceId}
      memoryId={data.detail.card.id}
      epoch={data.detail.space_epoch}
    />
  {:else}
    <ProtectedDetailPage {data} />
  {/if}
{/key}
