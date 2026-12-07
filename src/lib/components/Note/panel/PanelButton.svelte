<script lang="ts">
  import { icons, type IconName } from "../dock/icons";

  interface Props {
    label: string;
    text?: string;
    icon?: IconName;
    action?: string;
    pressed?: boolean;
    disabled?: boolean;
    swatch?: string;
    face?: string;
    tone?: "plain" | "danger";
    onclick?: (event: MouseEvent) => void;
  }

  let {
    label,
    text,
    icon,
    action,
    pressed,
    disabled = false,
    swatch,
    face,
    tone = "plain",
    onclick,
  }: Props = $props();
</script>

<button
  type="button"
  class="panel-button"
  class:pressed
  class:glyph-only={!!icon && !text}
  class:swatch-only={!!swatch && !text}
  class:danger={tone === "danger"}
  data-panel-action={action}
  aria-label={label}
  aria-pressed={pressed}
  {disabled}
  style:font-family={face}
  style:--swatch={swatch}
  onmousedown={event => event.preventDefault()}
  {onclick}
>
  {#if swatch}<span class="swatch" aria-hidden="true"></span>{/if}
  {#if icon}<span class="glyph">{@html icons[icon]}</span>{/if}
  {#if text}<span class="word">{text}</span>{/if}
</button>

<style>
  .panel-button {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: var(--panel-control, 36px);
    min-height: var(--panel-control, 36px);
    padding: 0 12px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.74);
    font-size: 0.875rem;
    line-height: 1.2;
    white-space: nowrap;
    -webkit-tap-highlight-color: transparent;
    transition:
      background-color 150ms ease,
      color 150ms ease;
  }

  .panel-button.glyph-only,
  .panel-button.swatch-only {
    padding: 0;
  }

  .panel-button.danger {
    color: #f87171;
  }

  @media (hover: hover) {
    .panel-button:hover:not(:disabled) {
      background: rgb(255 255 255 / 0.08);
      color: rgb(255 255 255 / 0.95);
    }

    .panel-button.pressed:hover:not(:disabled) {
      background: rgb(127 208 240 / 0.16);
      color: var(--nk-cyan-soft);
    }
  }

  .panel-button:active:not(:disabled) {
    background: rgb(255 255 255 / 0.12);
  }

  .panel-button.pressed,
  .panel-button.pressed:active:not(:disabled) {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .panel-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .panel-button:disabled {
    opacity: 0.34;
  }

  .glyph {
    display: inline-flex;
    width: 18px;
    height: 18px;
    pointer-events: none;
  }

  .glyph :global(svg) {
    width: 100%;
    height: 100%;
  }

  .word {
    pointer-events: none;
  }

  .swatch {
    width: 22px;
    height: 22px;
    border: 1px solid rgb(255 255 255 / 0.2);
    border-radius: 999px;
    background: var(--swatch);
    pointer-events: none;
  }

  .panel-button.pressed .swatch {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .panel-button {
      transition: none;
    }
  }
</style>
