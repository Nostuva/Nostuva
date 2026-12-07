<script lang="ts">
  import SpacePage from "$lib/components/Spaces/SpacePage.svelte";
  import { sessionSpaces } from "$runes";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();
  const authorization = $derived(sessionSpaces.authorization(data.space.id));
</script>

{#if authorization && sessionSpaces.stillAuthorized(data.space.id, data.authorization)}
  {#key `${data.space.id}:${data.space.epoch}`}
    <SpacePage vault={data.space} />
  {/key}
{/if}
