<script lang="ts">
  import { icons, tableIcons, type IconName } from "./icons";

  interface Props {
    icon?: IconName;
    label: string;
    text?: string;
    id?: string;
    active?: boolean;
    disabled?: boolean;
    expanded?: boolean;
    popup?: boolean;
    swatch?: string;
    onclick?: (event: MouseEvent) => void;
  }

  let {
    icon,
    label,
    text,
    id,
    active,
    disabled = false,
    expanded,
    popup = false,
    swatch,
    onclick,
  }: Props = $props();

  const pictureGlyph = $derived(!!icon && tableIcons.includes(icon));
</script>

<button
  type="button"
  class="dock-button"
  class:active
  class:labelled={!!text && popup}
  data-dock-item
  data-dock={id}
  aria-label={label}
  title={label}
  aria-pressed={popup ? undefined : active}
  aria-haspopup={popup ? "menu" : undefined}
  aria-expanded={popup ? !!expanded : undefined}
  {disabled}
  tabindex="-1"
  onmousedown={event => event.preventDefault()}
  {onclick}
>
  {#if icon}<span class="glyph" class:picture={pictureGlyph}
      >{@html icons[icon]}</span
    >{/if}
  {#if text}<span class="text">{text}</span>{/if}
  {#if swatch}<span class="swatch" style:background={swatch}></span>{/if}
  {#if popup && text}<span class="caret">{@html icons.chevronDown}</span>{/if}
  {#if popup && !text}<span class="corner">{@html icons.chevronDown}</span>{/if}
</button>

<style>
  .dock-button {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-width: var(--dock-button, 36px);
    height: var(--dock-button, 36px);
    padding: 0 8px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.68);
    font-size: 0.8125rem;
    line-height: 1;
    white-space: nowrap;
    transition:
      background-color 150ms ease,
      color 150ms ease;
  }

  .dock-button.labelled {
    min-width: calc(var(--dock-label, 116px));
    justify-content: space-between;
    padding-inline: 10px 8px;
  }

  @media (hover: hover) {
    .dock-button:hover:not(:disabled) {
      background: rgb(255 255 255 / 0.08);
      color: rgb(255 255 255 / 0.95);
    }

    .dock-button.active:hover:not(:disabled) {
      background: rgb(127 208 240 / 0.16);
      color: var(--nk-cyan-soft);
    }
  }

  .dock-button:active:not(:disabled) {
    background: rgb(255 255 255 / 0.12);
  }

  .dock-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .dock-button.active,
  .dock-button.active:active:not(:disabled) {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .dock-button:disabled {
    opacity: 0.34;
    cursor: default;
  }

  .glyph {
    display: inline-flex;
    width: 18px;
    height: 18px;
    pointer-events: none;
  }

  .glyph.picture {
    width: 22px;
    height: 22px;
  }

  .glyph :global(svg),
  .caret :global(svg) {
    width: 100%;
    height: 100%;
  }

  .text {
    flex: 1 1 auto;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .caret {
    display: inline-flex;
    width: 12px;
    height: 12px;
    opacity: 0.6;
    pointer-events: none;
  }

  .corner {
    position: absolute;
    right: 5px;
    bottom: 5px;
    width: 9px;
    height: 9px;
    opacity: 0.5;
    pointer-events: none;
  }

  .corner :global(svg) {
    width: 100%;
    height: 100%;
  }

  .swatch {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 6px;
    height: 6px;
    border-radius: 999px;
    pointer-events: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .dock-button {
      transition: none;
    }
  }
</style>
