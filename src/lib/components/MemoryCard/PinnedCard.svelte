<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import {
    fileDocument,
    filePdf,
    link,
    microphone,
    play,
    imagePlaceholder,
  } from "$lib/assets/icons";
  import { getMemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import {
    memoryDisplayTitle,
    memoryTypeLabel,
  } from "$lib/utils/memoryTypeLabel";
  import type { Memory } from "$types";
  import { formatDate } from "$lib/utils/formatDate";

  let { memory }: { memory: Memory } = $props();

  const grid = getMemoryGrid();
  const selecting = $derived(grid.selection.active);
  const selected = $derived(grid.selection.has(memory.id));

  const TYPE_ICONS: Record<string, typeof fileDocument> = {
    note: fileDocument,
    link,
    image: imagePlaceholder,
    video: play,
    file: fileDocument,
    document: filePdf,
    voice: microphone,
  };

  const icon = $derived(TYPE_ICONS[memory.type] ?? fileDocument);
  const typeLabel = $derived(memoryTypeLabel(memory.type));
  const heading = $derived(memoryDisplayTitle(memory));

  const shortDate = $derived.by(() => {
    const raw = memory.date_at ?? memory.created_at;
    if (!raw) return "";
    const ms = raw < 1e12 ? raw * 1000 : raw;
    return formatDate(ms, { year: "unlessCurrent" });
  });
</script>

<a
  href="/{memory.id}"
  draggable="false"
  data-sveltekit-preload-data="tap"
  role={selecting ? "checkbox" : undefined}
  aria-checked={selecting ? selected : undefined}
  aria-haspopup={selecting ? undefined : "menu"}
  onclick={event => {
    if (!grid.handleClick(event, memory)) grid.rememberList();
  }}
  {@attach grid.activation(memory)}
  class={[
    "pinned-tile relative flex w-full items-center gap-2 overflow-hidden rounded-xl border bg-(--nk-surface) p-2 focus-visible:ring-2 focus-visible:ring-white/20 focus-visible:outline-none",
    selected ? "border-white/35 ring-1 ring-white/15" : "border-white/7",
  ]}
>
  <span
    class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-white/5 text-white/50"
  >
    {#if selecting}
      <span
        class={[
          "flex size-5 items-center justify-center rounded-full border text-[0.6875rem] font-bold",
          selected
            ? "border-white/50 bg-white/25 text-white"
            : "border-white/15 bg-black/40 text-transparent",
        ]}
        aria-hidden="true">✓</span
      >
    {:else}
      <Icon {icon} class="size-4" />
    {/if}
  </span>
  <span class="min-w-0">
    <span class="block truncate text-[0.8125rem] font-medium text-white/85"
      >{heading}</span
    >
    <span class="block truncate text-[0.6875rem] tracking-wide text-white/50">
      {typeLabel}{#if shortDate}&nbsp;·&nbsp;{shortDate}{/if}
    </span>
  </span>
</a>
