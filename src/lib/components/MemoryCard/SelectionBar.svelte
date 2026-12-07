<script lang="ts">
  import type { MemorySelection } from "$lib/runes/memorySelection.svelte";
  import BulkActions from "$lib/components/Shell/BulkActions.svelte";
  import BarFrame from "./BarFrame.svelte";

  let { selection }: { selection: MemorySelection } = $props();
</script>

{#if selection.active && selection.count > 0}
  <BarFrame
    label="Selected memories"
    count={selection.count}
    onClear={() => selection.clear()}
  >
    <BulkActions {selection} surface="bar" withDone={false} withCount={false} />
  </BarFrame>
{/if}
