<script lang="ts">
  import NameInPlace from "$lib/components/Spaces/NameInPlace.svelte";
  import SpacePage from "$lib/components/Spaces/SpacePage.svelte";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();
</script>

<SpacePage {data}>
  {#snippet nameEditor(id, ondone)}
    <NameInPlace space={data.space} {id} {ondone} />
  {/snippet}
</SpacePage>
