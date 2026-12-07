<script lang="ts">
  import { Icon } from "$components";
  import { arrowLeft, aurora, moreHorizontal, bookmark } from "$icons";
  import { formFactor } from "$lib/runes/formFactor.svelte";

  import type { Snippet } from "svelte";

  interface Props {
    isPinned?: boolean;
    isPinning?: boolean;
    afterBookmark?: Snippet;
    beforeBookmark?: Snippet;
    status?: Snippet;
    hasStatus?: boolean;
    hidden?: boolean;
    overlay?: boolean;
    backOnly?: boolean;
    sidebarToggle?: Snippet;
    backHref?: string;
    onBack?: (e: MouseEvent) => void;
    onTogglePin?: () => void;
  }

  let {
    isPinned = false,
    isPinning = false,
    afterBookmark,
    beforeBookmark,
    status,
    hasStatus = false,
    hidden = false,
    overlay = false,
    backOnly = false,
    sidebarToggle,
    backHref = "/",
    onBack,
    onTogglePin,
  }: Props = $props();
</script>

<header
  class={[
    "topbar z-30 flex items-center justify-between",
    overlay
      ? "topbar-overlay"
      : backOnly
        ? "pointer-events-none pt-[var(--app-top-gap)] pb-1"
        : "px-5 pt-[var(--app-top-gap)] pb-1",
  ]}
  class:hidden
>
  {#if backOnly}
    <a
      href={backHref}
      data-back-control
      onclick={onBack}
      aria-label="Back"
      data-memory-top-chip
      class="back-chip"
    >
      <Icon icon={arrowLeft} class="size-5" />
    </a>
  {:else}
    <a
      href={backHref}
      data-back-control
      onclick={onBack}
      class="group flex min-h-11 min-w-11 items-center gap-2 text-white/50 transition-all duration-200 hover:text-white/80"
    >
      <Icon icon={arrowLeft} class="size-6" />
      <span
        class="text-sm font-medium opacity-0 transition-all duration-300 group-hover:opacity-100"
        style="transform: translateX(-4px); transition: transform 300ms, opacity 300ms;"
        >Back</span
      >
    </a>

    <!-- Right: actions -->
    <div class="flex items-center gap-2">
      {#if hasStatus && !formFactor.compact}{@render status?.()}{/if}
      {@render sidebarToggle?.()}
      {@render beforeBookmark?.()}
      <button
        type="button"
        class="flex size-11 items-center justify-center rounded-xl focus-visible:ring-2 focus-visible:ring-white/20 focus-visible:outline-none disabled:opacity-50 {isPinned
          ? 'text-(--nk-amber)'
          : 'text-white/50 hover:text-white/70'}"
        onclick={onTogglePin}
        disabled={isPinning}
        aria-label={isPinned ? "Unpin" : "Pin"}
        aria-pressed={isPinned}
      >
        <Icon icon={bookmark} class="size-5" />
      </button>
      {@render afterBookmark?.()}
    </div>
  {/if}
</header>

<style>
  .topbar {
    animation: soft-rise 320ms ease-out both;
  }

  .topbar.hidden {
    display: none;
  }

  .back-chip {
    pointer-events: auto;
    display: grid;
    place-items: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 999px;
    background: rgb(20 26 21 / 0.9);
    box-shadow:
      inset 0 0 0 1px rgb(244 230 205 / 0.16),
      0 8px 18px -6px rgb(0 0 0 / 0.55);
    color: rgb(244 230 205 / 0.92);
    transition: background 160ms ease-out;
  }

  .back-chip:hover {
    background: rgb(34 42 36 / 0.94);
  }

  .back-chip:focus-visible {
    outline: 2px solid rgb(244 230 205 / 0.9);
    outline-offset: 2px;
  }

  .topbar-overlay {
    position: absolute;
    top: var(--app-safe-area-top);
    right: 0;
    left: 0;
    padding: 0 1rem;
    pointer-events: none;
  }

  .topbar-overlay > :global(*),
  .topbar-overlay :global(a),
  .topbar-overlay :global(button) {
    pointer-events: auto;
  }

  .topbar-overlay :global(a),
  .topbar-overlay :global(button) {
    justify-content: center;
    border-radius: 999px;
    background: rgba(10, 10, 12, 0.55);
    backdrop-filter: blur(8px);
  }

  .topbar-overlay :global(a > span) {
    display: none;
  }
</style>
