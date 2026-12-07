<script lang="ts">
  import SpaceGlyph from "$lib/components/Spaces/SpaceGlyph.svelte";
  import AutomaticSpaceLabel from "../Spaces/AutomaticSpaceLabel.svelte";
  import { goto } from "$app/navigation";
  import type { Space } from "$lib/db";
  import { dismissable, portal } from "$lib/attachments";
  import { spaceSettings } from "$runes";
  import {
    getSpaceImageUrl,
    getSpaceInitial,
    getSpaceLabel,
  } from "$lib/utils/spaces";
  import Glyph from "./Glyph.svelte";
  import { hold } from "./hold";
  import { search } from "./search.svelte";

  let {
    spaces,
    scope,
    onChosen,
    showAll = true,
    emptyText = "No spaces yet.",
  }: {
    spaces: Space[];
    scope: Space | null;
    onChosen: () => void;
    showAll?: boolean;
    emptyText?: string;
  } = $props();

  const MENU_EDGE = 12;

  let menu = $state<{
    space: Space;
    left: number;
    top: number;
    tileTop: number;
  } | null>(null);
  let menuElement = $state<HTMLElement>();

  async function chooseAll() {
    onChosen();
    const href = await search.hrefFor();
    if (href) void goto(href, { reset: false });
  }

  function chooseSpace(space: Space) {
    onChosen();
    void goto(`/spaces/${space.slug}`);
  }

  function openMenu(space: Space, tile: HTMLElement) {
    const rect = tile.getBoundingClientRect();
    menu = {
      space,
      left: rect.left + 12,
      top: rect.bottom - 8,
      tileTop: rect.top,
    };
  }

  function placeMenu() {
    if (!menu || !menuElement) return;
    const { offsetWidth: width, offsetHeight: height } = menuElement;
    const fitsBelow = menu.top + height <= window.innerHeight - MENU_EDGE;
    const left = Math.min(
      Math.max(MENU_EDGE, menu.left),
      window.innerWidth - width - MENU_EDGE,
    );
    const top = fitsBelow
      ? menu.top
      : Math.max(MENU_EDGE, menu.tileTop + 8 - height);
    menuElement.style.left = `${left}px`;
    menuElement.style.top = `${top}px`;
  }

  $effect(placeMenu);

  function openSpace(space: Space, settings: boolean) {
    menu = null;
    onChosen();
    spaceSettings.showSettings = settings;
    void goto(`/spaces/${space.slug}`);
  }

  function tileHold(space: Space): (node: HTMLElement) => void | (() => void) {
    return node => hold(() => openMenu(space, node))(node);
  }
</script>

<ul class="tiles" role="menu" aria-label="Spaces">
  {#if showAll}
    <li class="all">
      <button
        type="button"
        role="menuitemradio"
        aria-checked={!scope}
        class="all-row"
        class:current={!scope}
        onclick={chooseAll}
      >
        <Glyph name="spaces" size={18} />
        All memories
      </button>
    </li>
  {/if}
  {#each spaces as space (space.id)}
    {@const image = getSpaceImageUrl(space)}
    <li>
      <button
        type="button"
        role="menuitemradio"
        aria-checked={scope?.id === space.id}
        class="tile"
        class:current={scope?.id === space.id}
        onclick={() => chooseSpace(space)}
        {@attach hold(node => openMenu(space, node))}
      >
        <span class="cover">
          {#if image}
            <img src={image} alt="" />
          {:else}
            <span class="initial"
              >{space.icon?.trim() || getSpaceInitial(space)}</span
            >
          {/if}
        </span>
        <span class="meta">
          <span class="name">
            {#if image}<SpaceGlyph {space} size={13} />{/if}
            <span class="label">{getSpaceLabel(space)}</span>
            {#if space.locked_tag_count}
              <Glyph name="lock" size={12} class="text-white/60" />
            {/if}
          </span>
          {#if space.is_automatic}<AutomaticSpaceLabel />{/if}
          <span class="count">
            {space.memory_count}
            {space.memory_count === 1 ? "memory" : "memories"}
          </span>
        </span>
      </button>
    </li>
  {:else}
    {#if emptyText}<li class="empty">{emptyText}</li>{/if}
  {/each}
</ul>

{#if menu}
  {@const target = menu.space}
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    use:portal
    data-space-menu
    bind:this={menuElement}
    {@attach dismissable({ onDismiss: () => (menu = null) })}
  >
    <button
      type="button"
      role="menuitem"
      onclick={() => openSpace(target, false)}
    >
      Open space
    </button>
    <button
      type="button"
      role="menuitem"
      onclick={() => openSpace(target, true)}
    >
      Space settings
    </button>
  </div>
{/if}

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }

  .all {
    grid-column: 1 / -1;
  }

  .all-row {
    display: flex;
    width: 100%;
    min-height: 44px;
    align-items: center;
    gap: 10px;
    border-radius: 12px;
    padding: 0 12px;
    font-size: 14px;
    color: rgb(255 255 255 / 0.75);
  }

  .tile {
    display: flex;
    width: 100%;
    min-height: 56px;
    align-items: center;
    gap: 10px;
    border-radius: 12px;
    padding: 6px 8px;
    text-align: left;
    user-select: none;
    -webkit-user-select: none;
  }

  .all-row:hover,
  .tile:hover,
  .all-row:focus-visible,
  .tile:focus-visible {
    background: rgb(255 255 255 / 0.06);
    outline: none;
  }

  .current {
    background: rgb(255 255 255 / 0.09);
    box-shadow: inset 0 0 0 1.5px var(--nk-cyan);
  }

  .cover {
    display: grid;
    width: 40px;
    height: 40px;
    flex: none;
    place-items: center;
    overflow: hidden;
    border-radius: 10px;
    background: rgb(255 255 255 / 0.08);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .initial {
    font-size: 15px;
    font-weight: 600;
    color: rgb(255 255 255 / 0.9);
  }

  .meta {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 6px;
    font-size: 14px;
    color: rgb(255 255 255 / 0.92);
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  .empty {
    grid-column: 1 / -1;
    padding: 10px 12px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.5);
  }

  .menu {
    position: fixed;
    z-index: 120;
    display: flex;
    min-width: 168px;
    flex-direction: column;
    padding: 4px;
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
    background: #0e131b;
    box-shadow: 0 18px 40px -10px rgb(0 0 0 / 0.8);
  }

  .menu button {
    min-height: 40px;
    border-radius: 8px;
    padding: 0 12px;
    text-align: left;
    font-size: 14px;
    color: rgb(255 255 255 / 0.8);
  }

  .menu button:hover,
  .menu button:focus-visible {
    background: rgb(255 255 255 / 0.08);
    color: white;
    outline: none;
  }
</style>
