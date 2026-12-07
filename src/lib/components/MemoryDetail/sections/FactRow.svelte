<script lang="ts">
  import type { Snippet } from "svelte";
  let {
    label,
    value,
    note,
    children,
  }: {
    label: string;
    value?: string | number;
    note?: string;
    children?: Snippet;
  } = $props();
</script>

<div class="detail-row">
  <dt class="shrink-0 text-white/50">{label}</dt>
  <dd class="min-w-0 text-right break-words text-white/90 tabular-nums">
    {value}{@render children?.()}
    {#if note}<small class="detail-note block">{note}</small>{/if}
  </dd>
</div>
