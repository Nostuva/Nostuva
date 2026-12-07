<script lang="ts">
  import type { Space } from "$lib/db";
  import type { SearchModel } from "./search.svelte";
  import QueryTokens from "./QueryTokens.svelte";

  let {
    scope,
    clearance,
    model,
    hidden = false,
  }: {
    scope: Space | null;
    clearance: string;
    model?: SearchModel;
    hidden?: boolean;
  } = $props();

  let element = $state<HTMLElement>();

  $effect(() => {
    if (!element) return;
    const node = element;
    const root = document.documentElement.style;
    const measure = () =>
      root.setProperty("--shell-tokens-height", `${node.offsetHeight}px`);
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    measure();
    return () => {
      observer.disconnect();
      root.removeProperty("--shell-tokens-height");
    };
  });
</script>

<div bind:this={element} class="stack" style:bottom={clearance}>
  {#if !hidden && model}
    <QueryTokens
      {scope}
      value={model.committed}
      compactOnly
      onremove={index => void model.removeBlock(index, null)}
    />
  {:else if !hidden}
    <QueryTokens {scope} />
  {/if}
</div>

<style>
  .stack {
    pointer-events: none;
    position: fixed;
    z-index: 55;
    left: 8px;
    right: 8px;
    transition: bottom 260ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  @media (prefers-reduced-motion: reduce) {
    .stack {
      transition-duration: 1ms;
    }
  }
</style>
