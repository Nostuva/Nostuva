<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { lock } from "$icons";
  import { trashCopy } from "$lib/trash/copy";
  import type { Memory } from "$types";
  import MemoryShell from "../cards/MemoryShell.svelte";

  let { memory }: { memory: Memory } = $props();
</script>

<MemoryShell variant="compact">
  <div
    class="flex min-h-20 flex-col items-center justify-center gap-2 text-center"
    data-memory-type={memory.type}
  >
    <Icon icon={lock} class="size-5 text-white/50" />
    <p class="text-xs text-white/50">{trashCopy.page.encrypted}</p>
  </div>
</MemoryShell>
