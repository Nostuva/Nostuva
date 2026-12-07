<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    note?: string;
    id?: string;
    children: Snippet;
  }

  let { title, note, id, children }: Props = $props();

  const headingId = $derived(
    `${id ?? title.toLowerCase().replace(/\W+/g, "-")}-heading`,
  );
</script>

<section {id} aria-labelledby={headingId} class="place-group mt-8 first:mt-0">
  <h2 id={headingId} class="nk-label font-sans font-normal">{title}</h2>
  {#if note}<p class="nk-body mt-1.5">{note}</p>{/if}
  <div class="mt-1 divide-y divide-white/6">{@render children()}</div>
</section>
