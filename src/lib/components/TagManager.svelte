<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { invalidate } from "$app/navigation";
  import { enrichMemoryManual } from "$commands";
  import { memoryStore } from "$lib/memoryStore";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { automaticTagKeys, type TagMeta, type AutoTag } from "$lib/db/tags";
  import { tagKey } from "$lib/utils/tagName";
  import type { MemoryColor } from "$lib/types/memories";

  interface Props {
    memoryId: string;
    tags: string[];
    tagMetas: Record<string, TagMeta | null>;
    autoTags?: AutoTag[];
    colors?: MemoryColor[];
    onEnrich?: () => void;
    canEnrich?: boolean;
  }

  let {
    memoryId,
    tags,
    tagMetas,
    autoTags = [],
    colors = [],
    onEnrich,
    canEnrich = true,
  }: Props = $props();

  const store = memoryStore();
  let newTag = $state("");
  let isAddingTag = $state(false);
  useLayer("menu", () => isAddingTag, handleCancel);

  const autoTagByKey = $derived(
    new Map(autoTags.map(tag => [tagKey(tag.tag_name), tag])),
  );
  const automaticKeys = $derived(automaticTagKeys(autoTags));

  function confidenceTitle(tag: string): string | undefined {
    const detail = autoTagByKey.get(tagKey(tag));
    if (!detail) return undefined;
    return detail.confidence != null
      ? `Added automatically · ${Math.round(detail.confidence * 100)}% confidence`
      : "Added automatically";
  }

  function hexTextColor(hex: string): string {
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    // Perceived luminance (WCAG formula)
    const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
    return luminance > 0.55 ? "rgba(0,0,0,0.75)" : "rgba(255,255,255,0.9)";
  }

  function enrich() {
    if (!store.allows("analysis")) return;
    if (onEnrich) onEnrich();
    else
      void enrichMemoryManual(memoryId, [
        "color",
        "embedding",
        "ocr",
        "vlm_tagging",
      ]);
  }

  function refreshAfterTagChange() {
    void store.refresh(memoryId);
    if (!store.sealed) void invalidate("memories:list");
  }

  async function addTag() {
    if (!newTag.trim()) return;
    const tag = newTag.trim().replace(/^#/, "");
    await store.tags.attach(memoryId, [tag]);
    newTag = "";
    isAddingTag = false;
    refreshAfterTagChange();
  }

  async function removeTag(tag: string) {
    await store.tags.detach(memoryId, [tag]);
    refreshAfterTagChange();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") addTag();
  }

  function handleCancel() {
    isAddingTag = false;
    newTag = "";
  }
  const spelling = store.allows("systemSpelling");
</script>

<div class="flex flex-wrap items-center gap-x-1">
  {#each tags as tag, i (tagKey(tag))}
    {@const meta = tagMetas[tag]}
    {@const automatic = automaticKeys.has(tagKey(tag))}
    <div class="tag-row">
      <span
        class="text-md flex items-center rounded-full border py-1 pr-0.5 pl-2.5 font-medium transition-all duration-200 {automatic
          ? 'border-dashed border-white/40 bg-white/3 text-white/70 italic'
          : 'border-white/65 bg-white/5 text-white/90'}"
        title={confidenceTitle(tag)}
        style="{meta?.color
          ? `background-color: ${meta.color}12; color: ${meta.color}cc; border-color: ${meta.color}20;`
          : ''} animation: synapse-fire 300ms ease-out {i * 40}ms both;"
      >
        {#if meta?.icon}<span class="mr-1">{meta.icon}</span>{/if}{tag}
        <button
          onclick={() => removeTag(tag)}
          class="tag-remove ml-0.5 text-white/60 transition-colors duration-200 hover:text-white"
          aria-label={automatic
            ? `Remove automatic tag ${tag}`
            : `Remove tag ${tag}`}
        >
          &times;
        </button>
      </span>
    </div>
  {/each}

  {#each colors as color, i (color.hex)}
    <div class="tag-row">
      <span
        class="inline-flex items-center rounded-full border px-2.5 py-1 font-mono text-xs font-medium"
        title="Colour in this image"
        style="background-color: {color.hex}; color: {hexTextColor(
          color.hex,
        )}; border-color: {color.hex}; animation: synapse-fire 300ms ease-out {(tags.length +
          i) *
          40}ms both;"
      >
        {color.hex}
      </span>
    </div>
  {/each}

  {#if isAddingTag}
    <div
      class="flex items-center gap-1"
      style="animation: synapse-fire 200ms ease-out both;"
    >
      <!-- svelte-ignore a11y_autofocus -->
      <input
        spellcheck={spelling ? undefined : false}
        {@attach sealedText(!spelling)}
        type="text"
        bind:value={newTag}
        placeholder="tag name"
        class="min-h-11 w-36 rounded-full border border-white/8 bg-white/3 px-3 py-1 text-sm text-white/75 placeholder-white/50 transition-all duration-300 focus:border-(--nk-cyan)/30 focus:shadow-[0_0_12px_rgba(127,208,240,0.08)] focus:outline-none"
        onkeydown={handleKeydown}
        onblur={handleCancel}
        autofocus
      />
      <button
        onclick={handleCancel}
        class="tag-hit text-lg leading-none text-white/50 transition-colors duration-200 hover:text-white/70"
        aria-label="Cancel"
      >
        &times;
      </button>
    </div>
  {:else}
    <button
      onclick={() => (isAddingTag = true)}
      class="tag-hit group"
      aria-label="Add tag"
    >
      <span
        class="text-md flex items-center rounded-full border border-dashed border-white/65 bg-white/5 px-2.5 py-1 text-white/90 transition-all duration-400 group-hover:border-white/90 group-hover:text-white"
      >
        +
      </span>
    </button>
  {/if}

  {#if store.allows("analysis")}
    <button
      onclick={enrich}
      disabled={!canEnrich}
      title={canEnrich
        ? "Re-analyze this memory"
        : "Analysis works on images only."}
      class="tag-hit group"
      aria-label="Enrich memory"
    >
      <span
        class="flex items-center rounded-full border border-dashed px-2.5 py-1 text-xs transition-all duration-400 {canEnrich
          ? 'border-white/8 text-white/50 group-hover:border-(--nk-amber)/25 group-hover:text-(--nk-amber)/50 group-hover:shadow-[0_0_8px_rgba(240,166,78,0.06)]'
          : 'cursor-not-allowed border-white/4 text-white/50'}"
      >
        enrich
      </span>
    </button>{/if}
</div>

<style>
  .tag-hit {
    display: grid;
    min-width: 44px;
    min-height: 44px;
    place-items: center;
    cursor: pointer;
  }

  .tag-row {
    display: grid;
    min-height: 44px;
    place-items: center;
  }

  .tag-remove {
    display: grid;
    min-width: 36px;
    min-height: 44px;
    margin-block: -10px;
    place-items: center;
    cursor: pointer;
  }

  .tag-hit:disabled {
    cursor: not-allowed;
  }
</style>
