<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { chevronDown } from "$icons";

  let {
    icon,
    label,
    pressed,
    mark,
    disabled = false,
    expanded,
    text,
    keepFocus = false,
    pin = false,
    anchor,
    menu = false,
    onclick,
  }: {
    icon?: string;
    label: string;
    pressed?: boolean;
    mark?: string | null;
    disabled?: boolean;
    expanded?: boolean;
    text?: string;
    keepFocus?: boolean;
    pin?: boolean;
    anchor?: string;
    menu?: boolean;
    onclick?: (event: MouseEvent) => void;
  } = $props();
</script>

<button
  type="button"
  class="tool-button"
  class:text={!!text}
  class:pin
  class:menu
  aria-label={label}
  title={label}
  aria-pressed={pressed}
  aria-expanded={expanded}
  data-popover-anchor={anchor}
  {disabled}
  {onclick}
  onmousedown={keepFocus ? event => event.preventDefault() : undefined}
>
  {#if icon}<Icon {icon} class="size-5" />{/if}
  {#if menu}<Icon icon={chevronDown} class="chevron size-3" />{/if}
  {#if text}<span class="label">{text}</span>{/if}
  {#if mark}<span class="mark" style:background={mark}></span>{/if}
</button>

<style>
  .tool-button {
    position: relative;
    display: inline-grid;
    flex: none;
    place-items: center;
    width: var(--target, 44px);
    height: var(--target, 44px);
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.85);
    -webkit-tap-highlight-color: transparent;
    transition:
      background-color 120ms,
      color 120ms;
  }

  .tool-button.text {
    width: auto;
    min-width: var(--target, 44px);
    padding-inline: 12px;
  }

  .tool-button.menu {
    grid-auto-flow: column;
    width: auto;
    min-width: var(--target, 44px);
    gap: 1px;
    padding-inline: 7px 5px;
  }

  .tool-button.menu :global(.chevron) {
    opacity: 0.6;
  }

  .tool-button[aria-expanded="true"] :global(.chevron) {
    transform: rotate(180deg);
    opacity: 0.9;
  }

  .label {
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .tool-button:active:not(:disabled) {
    background: rgb(255 255 255 / 0.12);
  }

  .tool-button[aria-pressed="true"],
  .tool-button[aria-expanded="true"] {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .tool-button.pin[aria-pressed="true"] {
    background: none;
    color: var(--nk-amber);
  }

  @media (hover: hover) {
    .tool-button:hover:not(:disabled):not([aria-pressed="true"]):not(
        [aria-expanded="true"]
      ) {
      background: rgb(255 255 255 / 0.08);
    }
  }

  .tool-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .tool-button:disabled {
    opacity: 0.35;
  }

  .mark {
    position: absolute;
    bottom: 6px;
    left: 50%;
    width: 14px;
    height: 3px;
    border-radius: 2px;
    transform: translateX(-50%);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.4);
  }
</style>
