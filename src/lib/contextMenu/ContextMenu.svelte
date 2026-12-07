<script lang="ts">
  import { tick } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { check } from "$icons";
  import { useLayer } from "$lib/runes/layers.svelte";
  import type { Item, Section } from "./model";
  import {
    menuItems,
    menuKeydown,
    placeMenu,
    watchDismiss,
    type MenuAnchor,
  } from "./shell";

  let {
    groups,
    anchor,
    onClose,
  }: {
    groups: Section[][];
    anchor: MenuAnchor;
    onClose: (restoreFocus: boolean) => void;
  } = $props();

  let menuEl = $state<HTMLElement | null>(null);
  let width = $state(0);
  let height = $state(0);

  const position = $derived(placeMenu(anchor, width, height));

  function choose(entry: Item) {
    if (entry.disabled) return;
    onClose(false);
    void entry.run();
  }

  useLayer(
    "quickMenu",
    () => true,
    () => onClose(true),
  );

  $effect(() => {
    const stop = watchDismiss(
      () => menuEl,
      () => onClose(false),
    );
    void tick().then(() => menuItems(menuEl)[0]?.focus());
    return stop;
  });
</script>

{#snippet row(entry: Item)}
  <button
    type="button"
    role={entry.checked === undefined ? "menuitem" : "menuitemcheckbox"}
    aria-checked={entry.checked}
    class={[
      "row",
      entry.danger && "danger",
      entry.accent && "accent",
      !entry.icon && "bare",
    ]}
    disabled={entry.disabled}
    onmousedown={event => event.preventDefault()}
    onclick={() => choose(entry)}
  >
    {#if entry.icon}<Icon icon={entry.icon} class="size-4" />{/if}
    <span class="label">{entry.label}</span>
    {#if entry.checked}<Icon icon={check} class="tick size-3.5" />{/if}
    {#if entry.hint}<span class="hint">{entry.hint}</span>{/if}
  </button>
{/snippet}

{#snippet cell(entry: Item)}
  <button
    type="button"
    role="menuitem"
    data-cell="true"
    aria-label={entry.label}
    class={["cell", entry.danger && "danger", entry.accent && "accent"]}
    disabled={entry.disabled}
    title={entry.hint ? `${entry.label} ${entry.hint}` : entry.label}
    onmousedown={event => event.preventDefault()}
    onclick={() => choose(entry)}
  >
    <Icon icon={entry.icon ?? ""} class="size-[18px]" />
    <span>{entry.short ?? entry.label}</span>
  </button>
{/snippet}

<div
  bind:this={menuEl}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  class="context-menu"
  role="menu"
  tabindex="-1"
  aria-label="Context menu"
  style:left="{position.left}px"
  style:top="{position.top}px"
  style:visibility={width === 0 ? "hidden" : "visible"}
  onkeydown={event => menuKeydown(event, menuEl, onClose)}
  oncontextmenu={event => event.preventDefault()}
>
  {#each groups as group, index (index)}
    {#if index > 0}<div class="divider" role="separator"></div>{/if}
    {#each group as section, sectionIndex (sectionIndex)}
      {#if section.kind === "grid"}
        <div class="grid" style:--columns={section.columns}>
          {#each section.items as entry (entry.id)}{@render cell(entry)}{/each}
        </div>
      {:else}
        {#each section.items as entry (entry.id)}{@render row(entry)}{/each}
      {/if}
    {/each}
  {/each}
</div>

<style>
  .context-menu {
    position: fixed;
    z-index: 70;
    width: max-content;
    min-width: 14.5rem;
    max-width: 18rem;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 0.25rem;
    background: var(--nk-base);
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.875rem;
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.55);
    scrollbar-width: thin;
    user-select: none;
    animation: context-menu-in 120ms ease-out both;
  }

  .divider {
    height: 1px;
    margin: 0.25rem 0.5rem;
    background: rgba(255, 255, 255, 0.08);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    width: 100%;
    min-height: 2.25rem;
    padding: 0 0.75rem;
    border-radius: 0.625rem;
    font-size: 0.875rem;
    color: rgba(255, 255, 255, 0.78);
    text-align: left;
    white-space: nowrap;
  }

  .row.bare .label {
    font-weight: 500;
    color: #fff;
  }

  .label {
    flex: 1;
  }

  .hint {
    margin-left: 1.25rem;
    font-size: 0.75rem;
    letter-spacing: 0.02em;
    color: rgba(255, 255, 255, 0.34);
  }

  .context-menu :global(.tick) {
    color: var(--nk-cyan);
  }

  .row:hover:not(:disabled),
  .row:focus-visible,
  .cell:hover:not(:disabled),
  .cell:focus-visible {
    background: rgba(255, 255, 255, 0.07);
    color: #fff;
    outline: none;
  }

  .row:disabled,
  .row.bare:disabled .label {
    color: rgba(255, 255, 255, 0.3);
  }

  .row.accent :global(div),
  .cell.accent :global(div) {
    color: var(--nk-amber);
  }

  .row.danger,
  .cell.danger {
    color: rgba(252, 165, 165, 0.85);
  }

  .row.danger:hover:not(:disabled),
  .row.danger:focus-visible,
  .cell.danger:hover:not(:disabled),
  .cell.danger:focus-visible {
    background: rgba(239, 68, 68, 0.12);
    color: rgb(254, 202, 202);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 2px;
  }

  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.3rem;
    min-width: 3.5rem;
    padding: 0.55rem 0.25rem 0.45rem;
    border-radius: 0.625rem;
    font-size: var(--nk-text-label);
    letter-spacing: 0.01em;
    color: rgba(255, 255, 255, 0.72);
    white-space: nowrap;
  }

  .cell:disabled {
    color: rgba(255, 255, 255, 0.28);
  }

  @keyframes context-menu-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .context-menu {
      animation: none;
    }
  }
</style>
