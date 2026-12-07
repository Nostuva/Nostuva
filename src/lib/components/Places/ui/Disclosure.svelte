<script lang="ts">
  import type { Snippet } from "svelte";
  import { Icon } from "$components";
  import { chevronRight } from "$icons";

  let { summary, children }: { summary: string; children: Snippet } = $props();
</script>

<details class="nk-body group">
  <summary
    class="inline-flex min-h-11 cursor-pointer list-none items-center gap-1 rounded text-[0.8125rem] text-(--nk-cyan) focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) [&::-webkit-details-marker]:hidden"
  >
    {summary}
    <Icon
      icon={chevronRight}
      class="size-3.5 transition-transform duration-150 group-open:rotate-90 motion-reduce:transition-none"
    />
  </summary>
  <div class="mt-1 max-w-[62ch]">{@render children()}</div>
</details>
