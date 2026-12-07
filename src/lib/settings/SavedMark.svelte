<script lang="ts">
  import { saveFeedback } from "./saveFeedback.svelte";

  let { id }: { id: string } = $props();

  const saved = $derived(saveFeedback.isSaved(id));
</script>

<span
  aria-hidden="true"
  class={[
    "text-xs text-white/55 transition-opacity duration-200 motion-reduce:transition-none",
    saved ? "opacity-100" : "opacity-0",
  ]}
>
  Saved
</span>
<span class="sr-only" role="status">{saved ? "Saved" : ""}</span>
