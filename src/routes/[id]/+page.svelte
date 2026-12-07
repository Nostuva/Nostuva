<script lang="ts">
  import MemoryDetailView from "./MemoryDetailView.svelte";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();
</script>

{#key data.memory.id}
  <MemoryDetailView {data} />
{/key}
