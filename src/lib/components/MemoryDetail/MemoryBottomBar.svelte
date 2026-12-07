<script lang="ts">
  import { Icon } from "$components";
  import { grid, info, calendar } from "$icons";
  import { memoryDisplayTitle } from "$lib/utils/memoryTypeLabel";
  import { memoryDateLabel } from "./sections/infoMetadata";
  import type { Memory } from "$types";
  import type { CounterMeta } from "$lib/types/counters";

  export interface BottomBarAction {
    id: string;
    label: string;
    disabled?: boolean;
    active?: boolean;
    onClick?: () => void;
  }

  let {
    memory,
    counterMeta = null,
    infoOpen = $bindable(),
    calendarOpen = $bindable(),
    pdfPageNavOpen = $bindable(false),
  }: {
    memory: Memory;
    counterMeta?: CounterMeta | null;
    infoOpen: boolean;
    calendarOpen: boolean;
    pdfPageNavOpen?: boolean;
  } = $props();

  const actions: BottomBarAction[] = $derived.by(() => {
    const finalActions: BottomBarAction[] = [];
    if (memory.type === "document") {
      finalActions.push({
        id: "grid",
        label: "Pages",
        onClick: () => (pdfPageNavOpen = !pdfPageNavOpen),
      });
    }
    if (memory.type === "counter" && counterMeta?.kind === "increase_manual") {
      finalActions.push({
        id: "calendar",
        label: "Calendar",
        onClick: () => (calendarOpen = !calendarOpen),
      });
    }
    return finalActions;
  });

  const pillColor = $derived(
    counterMeta?.kind === "increase_manual" ? "#2DD4BF" : "#f0a64e",
  );
  const modePill = $derived(
    counterMeta?.kind === "increase_auto"
      ? "Auto ↑"
      : counterMeta?.kind === "increase_manual"
        ? "Manual ↑"
        : "Countdown ↓",
  );

  function getActionIcon(id: string): string {
    if (id === "grid") return grid;
    if (id === "calendar") return calendar;
    return grid;
  }
</script>

<nav
  class="bottom-bar"
  aria-label="Memory actions"
  data-pond-keepout
  data-memory-bottom-bar
>
  <!-- Left: title + subtitle -->
  <div class="min-w-0 flex-1">
    <p class="truncate text-sm font-medium text-white/85">
      {memoryDisplayTitle(memory)}
    </p>
    <p class="truncate text-xs text-white/50">
      {memoryDateLabel(memory)}
    </p>
  </div>

  <!-- Center: mode pill -->
  {#if memory.type === "counter" && counterMeta}
    <div
      class="shrink-0 rounded-full border px-3 py-1 text-xs font-medium"
      style="border-color: {pillColor}4d; background: {pillColor}1a; color: {pillColor};"
    >
      {modePill}
    </div>
  {/if}

  <!-- Right: action buttons + info -->
  <div class="flex shrink-0 items-center gap-1">
    {#each actions as action (action.id)}
      <button
        type="button"
        class="action-btn action-{action.id} {action.disabled
          ? 'cursor-not-allowed opacity-35'
          : ''}"
        disabled={action.disabled}
        onclick={action.onClick}
        aria-label={action.label}
        title={action.label}
      >
        <Icon icon={getActionIcon(action.id)} class="size-5" />
      </button>
    {/each}

    <button
      type="button"
      class="info-btn"
      class:active={infoOpen}
      aria-expanded={infoOpen}
      onclick={() => (infoOpen = !infoOpen)}
      aria-label="Memory info"
    >
      <Icon icon={info} class="size-5" />
    </button>
  </div>
</nav>

<style>
  .bottom-bar {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 1.25rem;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
    background: rgba(10, 10, 12, 0.88);
    backdrop-filter: blur(16px);
  }

  .action-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.45);
    transition:
      background 150ms,
      color 150ms;
  }

  @media not all and (hover: hover) and (pointer: fine) {
    .action-grid {
      display: none;
    }
  }

  .action-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.8);
  }

  .info-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 50%;
    border: 1px solid rgba(240, 166, 78, 0.3);
    background: rgba(240, 166, 78, 0.08);
    color: rgb(240, 166, 78);
    transition:
      background 150ms,
      border-color 150ms;
  }

  .info-btn.active {
    border-color: var(--nk-cyan, #7fd0f0);
    background: rgb(127 208 240 / 0.12);
    color: var(--nk-cyan, #7fd0f0);
  }

  .action-btn:focus-visible,
  .info-btn:focus-visible {
    outline: 2px solid var(--nk-cyan, #7fd0f0);
    outline-offset: 3px;
  }

  @media (min-width: 900px) {
    .bottom-bar {
      gap: 1rem;
      background: var(--nk-base, #09090b);
      backdrop-filter: none;
    }
  }

  .info-btn:hover {
    background: rgba(240, 166, 78, 0.14);
    border-color: rgba(240, 166, 78, 0.5);
  }
</style>
