<script lang="ts">
  import type { Snippet } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "$lib/components/Icon.svelte";
  import { close } from "$icons";
  import { trashCopy } from "$lib/trash/copy";

  let {
    label,
    count,
    onClear,
    children,
  }: {
    label: string;
    count: number;
    onClear: () => void;
    children: Snippet;
  } = $props();
</script>

<div
  class="pointer-events-none fixed inset-x-0 bottom-0 z-50 flex justify-center px-3 pb-[calc(var(--app-safe-area-bottom)+0.75rem)]"
>
  <div
    transition:fly={{ y: 16, duration: 180 }}
    role="toolbar"
    aria-label={label}
    class="bar pointer-events-auto flex max-w-full items-center gap-1 rounded-2xl border border-white/10 bg-(--nk-surface-raised) p-1 pl-3 shadow-[0_10px_32px_rgba(0,0,0,0.55)]"
  >
    <span class="pr-1 text-sm whitespace-nowrap text-white/60">
      {trashCopy.selection.selected(count)}
    </span>
    {@render children()}
    <button
      type="button"
      onclick={onClear}
      aria-label="Clear selection"
      class="bar-button bar-icon"
    >
      <Icon icon={close} class="size-4" />
    </button>
  </div>
</div>

<style>
  .bar :global(.bar-button) {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 2.75rem;
    padding: 0 0.75rem;
    border-radius: 0.75rem;
    font-size: 0.875rem;
    white-space: nowrap;
    color: rgba(255, 255, 255, 0.7);
    transition:
      background-color 140ms,
      color 140ms;
  }

  .bar :global(.bar-icon) {
    min-width: 2.75rem;
    padding: 0;
  }

  .bar :global(.bar-button:hover:not(:disabled)),
  .bar :global(.bar-button:focus-visible) {
    background: rgba(255, 255, 255, 0.07);
    color: #fff;
    outline: none;
  }

  .bar :global(.bar-button:disabled) {
    opacity: 0.4;
  }
</style>
