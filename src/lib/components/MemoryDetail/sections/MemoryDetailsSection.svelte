<script lang="ts">
  import { memoryStore } from "$lib/memoryStore";
  import { sealedText } from "$lib/attachments/sealedText";
  import { SystemTagUI } from "$components";
  import type { MemoryDetailProps } from "$types";
  import InfoTagsSection from "./InfoTagsSection.svelte";

  let {
    memory,
    tags,
    autoTags,
    todoMeta,
    persistence,
  }: Omit<MemoryDetailProps, "tagMetas"> = $props();
  let description = $derived(memory.description ?? "");

  const store = memoryStore();
  const spelling = store.allows("systemSpelling");
</script>

<section class="detail-section" aria-label="Tags and description">
  <h2>Tags</h2>
  <SystemTagUI memoryId={memory.id} {tags} {todoMeta} />
  <InfoTagsSection memoryId={memory.id} {tags} {autoTags} />
  <textarea
    spellcheck={spelling ? undefined : false}
    {@attach sealedText(!spelling)}
    aria-label="Description"
    class="detail-text-field mt-1.5 block min-h-16 w-full resize-y py-2.5 text-sm leading-relaxed pointer-coarse:text-base"
    bind:value={description}
    oninput={e =>
      persistence?.schedulePatch({ description: e.currentTarget.value })}
    placeholder="Add a description"
    rows="2"></textarea>
</section>
