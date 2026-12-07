<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { fileArchive, fileDocument, filePdf } from "$lib/assets/icons";
  import type { CardProps } from "./registry";
  import { documentInfo, fileMeta } from "./documentProps";
  import MemoryShell from "../cards/MemoryShell.svelte";

  let { memory, variant = "compact" }: CardProps = $props();

  const fileInfo = $derived(documentInfo(memory, "File"));

  const iconType = $derived.by(() => {
    const m = fileInfo.mimeType;
    if (!m) return "document";
    if (m === "application/pdf") return "pdf";
    if (
      m.includes("zip") ||
      m.includes("archive") ||
      m.includes("tar") ||
      m.includes("gzip")
    )
      return "archive";
    return "document";
  });
</script>

<MemoryShell {variant}>
  <div class="flex min-w-0 items-center gap-2">
    <div
      class="flex size-7 shrink-0 items-center justify-center rounded-lg
        {iconType === 'pdf'
        ? 'bg-red-500/10 text-red-400'
        : iconType === 'archive'
          ? 'bg-yellow-500/10 text-yellow-400'
          : 'bg-blue-500/10 text-blue-400'}"
    >
      {#if iconType === "pdf"}
        <Icon icon={filePdf} class="size-4" />
      {:else if iconType === "archive"}
        <Icon icon={fileArchive} class="size-4" />
      {:else}
        <Icon icon={fileDocument} class="size-4" />
      {/if}
    </div>
    <span class="truncate text-[0.6875rem] tracking-wide text-white/50">
      {fileMeta(fileInfo)}
    </span>
  </div>

  <h3
    class="line-clamp-2 font-serif text-[0.9375rem] leading-snug font-semibold break-words text-white/90"
  >
    {fileInfo.name}
  </h3>
</MemoryShell>
