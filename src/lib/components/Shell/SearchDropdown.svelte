<script lang="ts">
  import { tick } from "svelte";
  import Toggle from "../Palette/Toggle.svelte";
  import {
    optionId,
    type DropdownMenu,
    type DropdownRow,
  } from "./dropdownModel";

  let {
    menu,
    cursor,
    surface,
    id = "search-popup",
    height = $bindable(0),
    onrun,
  }: {
    menu: DropdownMenu;
    cursor: number;
    surface: "row" | "dock";
    id?: string;
    height?: number;
    onrun: (row: DropdownRow) => void;
  } = $props();

  const TITLES = {
    start: "Add to search",
    tag: "Tags",
    type: "Type",
    has: "Has",
  } as const;

  const title = $derived(TITLES[menu.variant]);

  let list: HTMLUListElement | undefined = $state();

  $effect(() => {
    const index = cursor;
    void menu.rows;
    if (index < 0) return;
    void tick().then(() => {
      list
        ?.querySelector(`#${optionId(index)}`)
        ?.scrollIntoView({ block: "nearest" });
    });
  });

  function keepFocus(event: Event) {
    event.preventDefault();
  }

  function description(row: DropdownRow): string {
    const parts = [row.label];
    if (row.badge) parts.push(row.badge);
    if (row.meta) parts.push(row.meta);
    if (row.switchOn !== null) parts.push(row.switchOn ? "on" : "off");
    return parts.join(", ");
  }
</script>

<div
  class="dropdown"
  data-surface={surface}
  data-variant={menu.variant}
  role="presentation"
  bind:offsetHeight={height}
  onmousedown={keepFocus}
>
  <h3 class="nk-label title">{title}</h3>
  {#if menu.note}
    <p class="note" role="status">{menu.note}</p>
  {/if}
  <ul {id} bind:this={list} class="rows" role="listbox" aria-label={title}>
    {#each menu.rows as row, index (row.id)}
      <li
        class="row"
        class:active={cursor === index}
        class:separated={row.switchOn !== null && index > 0}
        role="presentation"
      >
        <button
          type="button"
          id={optionId(index)}
          role="option"
          aria-selected={cursor === index}
          aria-checked={row.switchOn ?? undefined}
          aria-label={description(row)}
          tabindex="-1"
          class="main"
          onmousedown={keepFocus}
          onclick={() => onrun(row)}
        >
          <span class="mark" aria-hidden="true">{row.mark}</span>
          <span class="label">{row.label}</span>
          {#if row.badge}
            <span class="badge">{row.badge}</span>
          {/if}
          {#if row.meta}
            <span class="meta">{row.meta}</span>
          {/if}
          {#if row.switchOn !== null}
            <Toggle on={row.switchOn} />
          {/if}
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .dropdown {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 5;
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
    background: #0f141c;
    padding: 4px 6px 6px;
    box-shadow: 0 18px 44px -12px rgb(0 0 0 / 0.75);
    animation: rise 160ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .dropdown[data-surface="row"] {
    top: calc(100% + 8px);
  }

  .dropdown[data-surface="dock"] {
    bottom: calc(100% + 10px + var(--shell-tokens-height, 0px));
  }

  .title {
    margin: 6px 8px 2px;
  }

  .note {
    margin: 2px 8px 4px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.6);
  }

  .rows {
    margin: 0;
    padding: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-color: rgb(255 255 255 / 0.18) transparent;
    scrollbar-width: thin;
  }

  .dropdown[data-surface="row"] .rows {
    max-height: min(calc(100dvh - 220px), 420px);
  }

  .dropdown[data-surface="dock"] .rows {
    max-height: min(
      calc(
        var(--app-usable-viewport-height, 100dvh) -
          var(--shell-stack-bottom, 72px) - var(--shell-tokens-height, 0px) -
          130px
      ),
      420px
    );
  }

  .row {
    border-radius: 10px;
    list-style: none;
    transition: background-color 120ms;
  }

  .row:hover {
    background: rgb(255 255 255 / 0.05);
  }

  .row.active {
    background: rgb(127 208 240 / 0.1);
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.38);
  }

  .row.separated {
    margin-top: 4px;
    border-top: 1px solid var(--nk-hairline);
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }

  .main {
    display: flex;
    width: 100%;
    min-width: 0;
    min-height: 40px;
    align-items: center;
    gap: 10px;
    border-radius: 10px;
    padding: 0 10px;
    text-align: left;
    font-size: 14px;
    color: rgb(255 255 255 / 0.9);
  }

  @media (pointer: coarse) {
    .main {
      min-height: 46px;
    }
  }

  .mark {
    width: 38px;
    flex: none;
    font-size: 12px;
    color: var(--nk-cyan);
  }

  .label {
    min-width: 8ch;
    flex: 1 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    flex: none;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.08);
    padding: 1px 7px;
    font-size: 11px;
    color: rgb(255 255 255 / 0.6);
  }

  .meta {
    min-width: 4ch;
    flex: 0 100 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  .main:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dropdown {
      animation: none;
    }

    .row {
      transition-duration: 1ms;
    }
  }
</style>
