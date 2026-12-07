<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    children: Snippet;
    resetKey?: string;
    onScrolled?: () => void;
    row: string;
  }

  const FADE_PX = 36;
  const EDGE_SLACK_PX = 2;

  let { children, resetKey = "", onScrolled, row }: Props = $props();

  let element = $state<HTMLElement>();
  let fadeLeft = $state(0);
  let fadeRight = $state(0);

  function measure() {
    if (!element) return;
    const max = element.scrollWidth - element.clientWidth;
    fadeLeft = element.scrollLeft > EDGE_SLACK_PX ? FADE_PX : 0;
    fadeRight = element.scrollLeft < max - EDGE_SLACK_PX ? FADE_PX : 0;
  }

  function watch(node: HTMLElement) {
    const resize = new ResizeObserver(measure);
    resize.observe(node);
    const mutate = new MutationObserver(measure);
    mutate.observe(node, { childList: true, subtree: true });
    measure();
    return () => {
      resize.disconnect();
      mutate.disconnect();
    };
  }

  $effect(() => {
    void resetKey;
    if (element) element.scrollLeft = 0;
    queueMicrotask(measure);
  });

  function scrolled() {
    measure();
    onScrolled?.();
  }
</script>

<div
  bind:this={element}
  class="dock-scroller"
  data-dock-scroll={row}
  style:--fade-left="{fadeLeft}px"
  style:--fade-right="{fadeRight}px"
  {@attach watch}
  onscroll={scrolled}
>
  {@render children()}
</div>

<style>
  .dock-scroller {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    min-width: 0;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    scrollbar-width: none;
    touch-action: pan-x;
    -webkit-mask-image: linear-gradient(
      90deg,
      transparent,
      #000 var(--fade-left),
      #000 calc(100% - var(--fade-right)),
      transparent
    );
    mask-image: linear-gradient(
      90deg,
      transparent,
      #000 var(--fade-left),
      #000 calc(100% - var(--fade-right)),
      transparent
    );
  }

  .dock-scroller::-webkit-scrollbar {
    display: none;
  }
</style>
