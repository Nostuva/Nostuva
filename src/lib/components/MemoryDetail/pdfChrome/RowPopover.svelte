<script lang="ts">
  import type { Snippet } from "svelte";
  import { dismissable, type DismissReason } from "$lib/attachments";

  let {
    label,
    anchor,
    list = false,
    onClose,
    children,
  }: {
    label: string;
    anchor: string;
    list?: boolean;
    onClose: () => void;
    children: Snippet;
  } = $props();

  const GAP = 6;
  const MARGIN = 12;
  let element = $state<HTMLElement>();

  function anchorElement(): HTMLElement | null {
    return document.querySelector<HTMLElement>(
      `[data-pdf-chrome="row"] [data-popover-anchor="${anchor}"]`,
    );
  }

  function place() {
    const origin = anchorElement();
    const row = origin?.closest<HTMLElement>(".row");
    if (!origin || !row || !element) return;
    const rect = origin.getBoundingClientRect();
    const span = element.offsetWidth;
    const left = Math.min(
      Math.max(MARGIN, rect.left),
      window.innerWidth - span - MARGIN,
    );
    element.style.top = `${row.getBoundingClientRect().bottom + GAP}px`;
    element.style.left = `${left}px`;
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
  class:list
  role="dialog"
  aria-label={label}
  tabindex="-1"
  data-row-popover={anchor}
  {@attach dismissable({
    onDismiss: dismiss,
    exclude: "[data-popover-anchor], [data-shape-color-popup]",
  })}
>
  {@render children()}
</div>

<style>
  .popover {
    --target: 36px;
    --panel-control: 36px;
    position: fixed;
    z-index: 90;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    box-sizing: border-box;
    max-width: calc(100vw - 24px);
    padding: 8px;
    border: 1px solid var(--nk-hairline);
    border-radius: 18px;
    background: #0e131b;
    color: rgb(255 255 255 / 0.85);
    font-size: 0.8125rem;
    box-shadow: 0 18px 44px -12px rgb(0 0 0 / 0.85);
    outline: none;
    animation: pop 160ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .popover.list {
    flex-direction: column;
    align-items: stretch;
    flex-wrap: nowrap;
    gap: 0;
    min-width: 200px;
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .popover {
      animation: none;
    }
  }
</style>
