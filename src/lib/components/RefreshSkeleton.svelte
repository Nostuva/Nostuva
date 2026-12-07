<script lang="ts">
  import type { Attachment } from "svelte/attachments";
  import { masonry } from "$lib/attachments";

  interface Props {
    cards: number[];
    /** How each card joins the grid; the self-packing masonry by default. */
    place?: Attachment<HTMLElement>;
  }

  const MAX_VISIBLE = 24;
  const FALLBACK_HEIGHTS = [112, 148, 96, 176, 128, 160, 104, 140];

  let { cards, place = masonry({ rowHeight: 1, gap: 0 }) }: Props = $props();

  const items = $derived(
    cards.length > 0 ? cards.slice(0, MAX_VISIBLE) : FALLBACK_HEIGHTS,
  );
</script>

{#each items as height, i (i)}
  <div
    class="skeleton-card relative mb-2 block overflow-hidden rounded-xl border border-white/7 bg-(--nk-surface)"
    style="height: {height}px;"
    aria-hidden="true"
    {@attach place}
  >
    <div class="skeleton-shimmer absolute inset-0"></div>
  </div>
{/each}

<style>
  .skeleton-shimmer {
    background:
      linear-gradient(
        90deg,
        transparent,
        rgba(255, 255, 255, 0.04),
        transparent
      ),
      rgba(255, 255, 255, 0.02);
    background-size:
      180% 100%,
      auto;
    animation: card-skeleton-shimmer 1200ms ease-in-out infinite;
  }

  @keyframes card-skeleton-shimmer {
    from {
      background-position:
        120% 0,
        0 0;
    }
    to {
      background-position:
        -80% 0,
        0 0;
    }
  }
</style>
