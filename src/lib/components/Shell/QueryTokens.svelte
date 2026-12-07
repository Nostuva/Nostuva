<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import type { Space } from "$lib/db";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import type { Block } from "$lib/types";
  import type { PinnedSpaceDate } from "$lib/commands/automaticSpaces";
  import { pinnedDateLabel } from "$lib/spaces/query";
  import { blockParts, blockText, dropBlock } from "$lib/search/blocks";
  import { buildSearchUrl } from "$lib/utils/searchUrl";
  import Glyph from "./Glyph.svelte";

  let {
    scope,
    value,
    readonly = false,
    pinned = [],
    compactOnly = false,
    onremove,
  }: {
    scope: Space | null;
    value?: Block[];
    readonly?: boolean;
    pinned?: PinnedSpaceDate[];
    compactOnly?: boolean;
    onremove?: (index: number) => void;
  } = $props();

  let shownRange = $state<string | null>(null);
  const blocks = $derived(value ?? page.data.searchBlocks ?? []);

  function drop(index: number) {
    if (onremove) return onremove(index);
    void goto(buildSearchUrl(dropBlock(blocks, index), scope?.slug), {
      reset: false,
    });
  }
</script>

{#if ((value && !compactOnly) || formFactor.compact) && blocks.length > 0}
  <ul class="tokens" aria-label="Search terms">
    {#each blocks as block, index (`${index}:${blockText(block)}`)}
      <li
        class="token"
        data-kind={block.kind}
        title={pinned.find(date => date.block_index === index)
          ? pinnedDateLabel(pinned.find(date => date.block_index === index)!)
          : undefined}
      >
        {#if readonly && pinned.some(date => date.block_index === index)}
          <button
            type="button"
            class="range"
            onclick={() => {
              const date = pinned.find(date => date.block_index === index)!;
              shownRange = shownRange ? null : pinnedDateLabel(date);
            }}
            ><span class="mark">{blockParts(block).mark}</span>{blockParts(
              block,
            ).value}</button
          >
        {:else}<span class="mark">{blockParts(block).mark}</span>{blockParts(
            block,
          ).value}{/if}
        {#if !readonly}<button
            type="button"
            aria-label="Remove {blockText(block)}"
            onclick={() => drop(index)}
          >
            <Glyph name="close" size={12} />
          </button>{/if}
      </li>
    {/each}
  </ul>
  {#if shownRange}<p class="nk-meta" role="status">{shownRange}</p>{/if}
{/if}

<style>
  .token button.range {
    padding: 0;
    width: auto;
    color: inherit;
    opacity: 1;
  }
  .tokens {
    pointer-events: auto;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin-bottom: 8px;
  }

  .token {
    display: flex;
    align-items: center;
    gap: 2px;
    border: 1px solid var(--nk-hairline);
    border-radius: 8px;
    background: var(--nk-surface);
    padding: 2px 4px 2px 10px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.85);
  }

  .mark {
    color: rgb(255 255 255 / 0.5);
  }

  .token[data-kind="date"],
  .token[data-kind="date"] .mark {
    color: var(--nk-cyan-soft);
  }

  .token[data-kind="tag"],
  .token[data-kind="tag"] .mark {
    color: var(--nk-cyan);
  }

  button {
    position: relative;
    display: grid;
    width: 28px;
    height: 28px;
    place-items: center;
    border-radius: 6px;
    color: rgb(255 255 255 / 0.6);
  }

  button::after {
    content: "";
    position: absolute;
    inset: -8px;
  }

  button:hover,
  button:focus-visible {
    color: white;
    outline: none;
    background: rgb(255 255 255 / 0.08);
  }
</style>
