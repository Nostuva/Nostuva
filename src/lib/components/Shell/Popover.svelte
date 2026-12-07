<script lang="ts">
  import type { Snippet } from "svelte";
  import { dismissable, type DismissReason } from "$lib/attachments";
  import { cycleTab } from "$lib/utils/focus";
  import type { PanelName } from "./types";

  let {
    label,
    panel,
    align,
    width,
    flush = false,
    trap = false,
    onClose,
    children,
  }: {
    label: string;
    panel: PanelName;
    align: "left" | "right" | "centre";
    width: number;
    flush?: boolean;
    trap?: boolean;
    onClose: () => void;
    children: Snippet;
  } = $props();

  let element = $state<HTMLElement>();

  function anchorElement(): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `[data-panel-anchor="${panel}"]`,
    );
  }

  function place() {
    const origin = anchorElement();
    if (!origin || !element) return;
    const rect = origin.getBoundingClientRect();
    const span = element.offsetWidth;
    const left =
      align === "left"
        ? rect.left
        : align === "right"
          ? rect.right - span
          : rect.left + rect.width / 2 - span / 2;
    const clamped = Math.min(Math.max(12, left), window.innerWidth - span - 12);
    element.style.left = `${clamped}px`;
    element.style.transformOrigin = `${rect.left + rect.width / 2 - clamped}px 0`;
  }

  function dismiss(reason: DismissReason) {
    onClose();
    if (reason === "escape") anchorElement()?.focus();
  }

  $effect(() => {
    place();
    element?.focus({ preventScroll: true });
  });
</script>

<svelte:window onresize={place} />

<div
  bind:this={element}
  class="popover"
  class:flush
  role="dialog"
  aria-label={label}
  tabindex="-1"
  style:--w="{width}px"
  onkeydown={event => trap && element && cycleTab(element, event)}
  {@attach dismissable({
    onDismiss: dismiss,
    exclude: "[data-panel-anchor], [data-space-menu]",
  })}
>
  {@render children()}
</div>

<style>
  .popover {
    outline: none;
    position: fixed;
    z-index: 90;
    top: 54px;
    width: min(var(--w), calc(100vw - 24px));
    max-height: min(820px, calc(100dvh - 72px));
    overflow-y: auto;
    border: 1px solid var(--nk-hairline);
    border-radius: 18px;
    background: #0e131b;
    padding: 10px;
    box-shadow: 0 28px 70px -14px rgb(0 0 0 / 0.85);
    animation: pop 180ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .popover.flush {
    padding: 0;
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.97);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .popover {
      animation: none;
    }
  }
</style>
