<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import { computePosition, flip, offset, shift } from "@floating-ui/dom";
  import { portal } from "$lib/attachments";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import MonthCalendar from "$lib/components/MonthCalendar.svelte";

  export interface PopoverAnchor {
    getBoundingClientRect: () => DOMRect;
  }

  interface Props {
    open: boolean;
    title: string;
    value?: string | null;
    min?: string | null;
    max?: string | null;
    monthdays?: number[];
    anchor?: PopoverAnchor | null;
    sheetOnly?: boolean;
    onSelect?: (iso: string) => void;
    onToggleMonthday?: (day: number) => void;
    onClose: () => void;
  }

  let {
    open,
    title,
    value = null,
    min = null,
    max = null,
    monthdays,
    anchor = null,
    sheetOnly = false,
    onSelect,
    onToggleMonthday,
    onClose,
  }: Props = $props();

  const POPOVER_MARGIN = 8;
  const wide = new MediaQuery("(min-width: 900px)");
  const asPopover = $derived(wide.current && !sheetOnly);

  let popover = $state<HTMLElement>();

  function choose(iso: string) {
    onSelect?.(iso);
    onClose();
  }

  function containsTarget(target: Node): boolean {
    return anchor instanceof Node && anchor.contains(target);
  }

  $effect(() => {
    const element = popover;
    if (!open || !asPopover || !element) return;
    const opener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    element.focus({ preventScroll: true });
    if (anchor) {
      void computePosition(anchor, element, {
        strategy: "fixed",
        placement: "bottom-start",
        middleware: [
          offset(6),
          flip({ padding: POPOVER_MARGIN }),
          shift({ padding: POPOVER_MARGIN }),
        ],
      }).then(({ x, y }) => {
        Object.assign(element.style, { left: `${x}px`, top: `${y}px` });
      });
    }

    function dismissOnOutsidePointer(event: PointerEvent) {
      if (!(event.target instanceof Node)) return;
      if (element?.contains(event.target) || containsTarget(event.target))
        return;
      swallowNextClick();
      onClose();
    }

    function swallowNextClick() {
      const swallow = (click: MouseEvent) => {
        click.stopPropagation();
        click.preventDefault();
        window.removeEventListener("click", swallow, true);
      };
      window.addEventListener("click", swallow, true);
      setTimeout(() => window.removeEventListener("click", swallow, true), 400);
    }

    document.addEventListener("pointerdown", dismissOnOutsidePointer, true);
    return () => {
      document.removeEventListener(
        "pointerdown",
        dismissOnOutsidePointer,
        true,
      );
      if (opener?.isConnected) opener.focus({ preventScroll: true });
    };
  });
</script>

{#snippet picker()}
  <div class="picker">
    <p class="picker-heading">{title}</p>
    <MonthCalendar
      active={open}
      {value}
      {min}
      {max}
      {monthdays}
      onSelect={choose}
      {onToggleMonthday}
      onEscape={onClose}
      onDone={onClose}
    />
  </div>
{/snippet}

<div class="picker-host" use:portal>
  {#if asPopover}
    {#if open}
      <div
        bind:this={popover}
        class="picker-popover"
        role="dialog"
        aria-label={title}
        tabindex="-1"
      >
        {@render picker()}
      </div>
    {/if}
  {:else}
    <BottomSheet
      presentation="sheet"
      stacked
      {open}
      {onClose}
      {title}
      variant="archive"
    >
      <div class="picker-sheet">
        {@render picker()}
      </div>
    </BottomSheet>
  {/if}
</div>

<style>
  .picker-host {
    display: contents;
  }

  .picker-sheet {
    max-width: 30rem;
    margin: 0 auto;
    padding: 0.25rem 1.1rem max(1.25rem, var(--app-safe-area-bottom));
  }

  .picker-popover {
    --month-row-height: 2.6rem;
    position: fixed;
    top: 0;
    left: 0;
    z-index: 9000;
    width: min(21rem, calc(100vw - 1rem));
    padding: 0.75rem 0.85rem 0.85rem;
    background: rgb(10 13 19);
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.5);
    outline: none;
  }

  .picker-heading {
    margin-bottom: 0.15rem;
    font-size: 0.75rem;
    font-weight: 500;
    color: rgb(255 255 255 / 0.5);
  }
</style>
