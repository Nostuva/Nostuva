<script lang="ts">
  import type { Snippet } from "svelte";
  import { dismissable, type DismissReason } from "$lib/attachments";
  import { isMenuGlyph } from "../menus/menuGlyphs";
  import MenuGlyph from "../menus/MenuGlyph.svelte";
  import { icons, type IconName } from "./icons";
  import { MIN_ROOM, placeBox, readArea } from "./visibleArea";

  export interface DockMenuItem {
    id: string;
    label: string;
    icon?: IconName;
    glyph?: string;
    checked?: boolean;
    swatch?: string;
    hint?: string;
  }

  interface Props {
    label: string;
    items?: DockMenuItem[];
    anchor: () => Element | null | undefined;
    columns?: number;
    wrap?: number;
    onPick?: (id: string) => void;
    onClose: (reason: DismissReason) => void;
    content?: Snippet;
  }

  let {
    label,
    items = [],
    anchor,
    columns = 1,
    wrap = 1,
    onPick,
    onClose,
    content,
  }: Props = $props();

  const swatches = $derived(columns > 1);

  const FADE_PX = 28;
  const EDGE_SLACK_PX = 2;

  let scroller = $state<HTMLElement>();
  let fadeTop = $state(0);
  let fadeBottom = $state(0);

  function measureFade() {
    if (!scroller) return;
    const max = scroller.scrollHeight - scroller.clientHeight;
    fadeTop = scroller.scrollTop > EDGE_SLACK_PX ? FADE_PX : 0;
    fadeBottom = scroller.scrollTop < max - EDGE_SLACK_PX ? FADE_PX : 0;
  }

  function keepInView(node: HTMLElement) {
    // The reduced-motion rule gives every property a tiny transition, which would hide a new position from the measuring below.
    node.style.setProperty("transition", "none", "important");
    function place() {
      const anchorBox = anchor()?.getBoundingClientRect();
      const dock = anchor()?.closest('[role="toolbar"]');
      if (!anchorBox || !dock) return;
      const dockBox = dock.getBoundingClientRect();
      const rowBox = dock
        .closest(".dock-limit")
        ?.querySelector(".status-row")
        ?.getBoundingClientRect();
      const reachTop = rowBox && rowBox.height > 0 ? rowBox.top : dockBox.top;
      const scrolled = scroller?.scrollTop ?? 0;
      node.style.maxHeight = "none";
      node.style.left = "0px";
      node.style.top = "0px";
      const natural = node.getBoundingClientRect();
      const input = {
        anchorLeft: anchorBox.left,
        dockTop: reachTop,
        dockBottom: dockBox.bottom,
        coverTop: rowBox && rowBox.height > 0 ? rowBox.bottom : undefined,
        width: natural.width,
        height: natural.height,
      };
      let placed = placeBox({ ...input, area: readArea(true) });
      if (placed.maxHeight < Math.min(natural.height, MIN_ROOM)) {
        placed = placeBox({ ...input, area: readArea(false) });
      }
      // A transformed or filtered ancestor makes fixed coordinates relative to itself.
      node.style.left = `${placed.left - natural.left}px`;
      node.style.top = `${placed.top - natural.top}px`;
      node.style.maxHeight = `${placed.maxHeight}px`;
      if (scroller) scroller.scrollTop = scrolled;
      node.style.visibility = "visible";
      measureFade();
    }
    function signature(): string {
      const boxes = [
        anchor(),
        anchor()?.closest('[role="toolbar"]'),
        document.querySelector(".bar-slot"),
        document.querySelector(".note-header .static-row"),
      ].map(element => {
        const box = element?.getBoundingClientRect();
        return box ? `${box.left}.${box.top}.${box.bottom}` : "";
      });
      const viewport = window.visualViewport;
      return `${boxes.join("|")}|${viewport?.offsetTop}.${viewport?.height}`;
    }
    let last = "";
    let frame = 0;
    function follow() {
      const now = signature();
      if (now !== last) {
        last = now;
        place();
      }
      frame = requestAnimationFrame(follow);
    }
    follow();
    const resize = new ResizeObserver(place);
    resize.observe(node);
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
    };
  }
</script>

<div
  class="dock-menu"
  class:swatches
  class:custom={!!content}
  role={content ? "dialog" : "menu"}
  aria-label={label}
  class:wrapped={wrap > 1}
  style:--columns={swatches ? columns : wrap}
  style:visibility="hidden"
  {@attach dismissable({ onDismiss: onClose, exclude: anchor })}
  {@attach keepInView}
>
  <div
    bind:this={scroller}
    class="menu-scroll"
    style:--fade-top="{fadeTop}px"
    style:--fade-bottom="{fadeBottom}px"
    onscroll={measureFade}
  >
    {#if content}
      {@render content()}
    {/if}
    {#each items as item (item.id)}
      <button
        type="button"
        class="item"
        class:dot={swatches}
        role="menuitemradio"
        aria-checked={item.checked ?? false}
        aria-label={swatches ? item.label : undefined}
        title={swatches ? item.label : undefined}
        data-menu-item={item.id}
        onmousedown={event => event.preventDefault()}
        onclick={() => onPick?.(item.id)}
      >
        {#if swatches}
          <span class="chip" style:--chip={item.swatch}></span>
        {:else}
          {#if item.glyph}
            <span class="glyph">
              {#if isMenuGlyph(item.glyph)}
                <MenuGlyph name={item.glyph} size={17} />
              {:else}
                <span class="glyph-text">{item.glyph}</span>
              {/if}
            </span>
          {:else if item.icon}
            <span class="glyph">{@html icons[item.icon]}</span>
          {/if}
          <span class="name">{item.label}</span>
          {#if item.hint}<span class="hint">{item.hint}</span>{/if}
        {/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .dock-menu {
    position: fixed;
    z-index: 5;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    min-width: 11rem;
    padding: 5px;
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
    background: rgb(6 8 12);
    animation: menu-in 150ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .menu-scroll {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 2px;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
    -webkit-mask-image: linear-gradient(
      180deg,
      transparent,
      #000 var(--fade-top),
      #000 calc(100% - var(--fade-bottom)),
      transparent
    );
    mask-image: linear-gradient(
      180deg,
      transparent,
      #000 var(--fade-top),
      #000 calc(100% - var(--fade-bottom)),
      transparent
    );
  }

  .menu-scroll::-webkit-scrollbar {
    display: none;
  }

  .dock-menu.custom {
    width: max-content;
    max-width: calc(100vw - 2 * 12px);
    min-width: 0;
  }

  .dock-menu.custom .menu-scroll {
    display: block;
  }

  .dock-menu.wrapped:not(.swatches) {
    width: min(20rem, calc(100vw - 2 * 12px));
    min-width: 0;
  }

  .dock-menu.swatches {
    min-width: 0;
  }

  .dock-menu.swatches .menu-scroll {
    grid-template-columns: repeat(var(--columns), var(--dock-button, 36px));
  }

  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--dock-button, 36px);
    padding: 0 12px 0 10px;
    border-radius: 8px;
    color: rgb(255 255 255 / 0.82);
    font-size: 0.8125rem;
    text-align: left;
    transition: background-color 150ms ease;
  }

  .item.dot {
    justify-content: center;
    width: var(--dock-button, 36px);
    padding: 0;
  }

  .item:hover,
  .item:focus-visible {
    background: rgb(255 255 255 / 0.08);
    outline: none;
  }

  .item[aria-checked="true"] {
    background: rgb(127 208 240 / 0.14);
    color: var(--nk-cyan-soft);
  }

  .glyph {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 17px;
    height: 17px;
  }

  .glyph-text {
    font-size: 0.75rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .glyph :global(svg) {
    width: 100%;
    height: 100%;
  }

  .name {
    flex: 1 1 auto;
  }

  .hint {
    color: rgb(255 255 255 / 0.4);
    font-size: 0.75rem;
  }

  .chip {
    width: 18px;
    height: 18px;
    border: 1px solid rgb(255 255 255 / 0.18);
    border-radius: 999px;
    background: var(--chip, transparent);
  }

  .item[aria-checked="true"] .chip {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  @keyframes menu-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dock-menu {
      animation: none;
    }
    .item {
      transition: none;
    }
  }
</style>
