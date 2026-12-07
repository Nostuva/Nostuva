<script lang="ts">
  import { onDestroy, onMount, tick, untrack, type Snippet } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import { detailPanels } from "$lib/runes/detailPanels.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import {
    createDragVelocity,
    rubberBand,
    shouldDismiss,
  } from "$lib/utils/dragGesture";
  import Icon from "$components/Icon.svelte";
  import { close } from "$icons";

  interface Props {
    open: boolean;
    onClose: () => void;
    children: Snippet;
    variant?: "default" | "archive" | "panel";
    title?: string;
    presentation?: "panel" | "sheet";
    stacked?: boolean;
    maxHeight?: string;
    opaque?: boolean;
    floatingPanelTopInset?: string;
    compactHeader?: boolean;
  }

  let {
    open,
    onClose,
    children,
    variant = "default",
    title = "Details",
    presentation = "panel",
    stacked = false,
    maxHeight = "85dvh",
    opaque = false,
    floatingPanelTopInset = "0px",
    compactHeader = false,
  }: Props = $props();
  const id = $props.id();
  const wide = new MediaQuery("(min-width: 900px)");
  const isPanel = $derived(wide.current && presentation === "panel");
  const reducedMotion = new MediaQuery("(prefers-reduced-motion: reduce)");
  const velocity = createDragVelocity();
  let visible = $state(false);
  let position = $state(100);
  let dragging = $state(false);
  let shell = $state<HTMLDivElement>();
  let handle = $state<HTMLButtonElement>();
  let opener: HTMLElement | null = null;
  let activation: HTMLElement | null = null;
  let activationTime = -Infinity;
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  let frame = 0;
  let generation = 0;
  let startX = 0;
  let startY = 0;
  let tracking = false;
  let fromHandle = false;
  let scrollTargets: HTMLElement[] = [];
  let wasScrolling = false;
  let suppressClickUntil = 0;
  let dragHeight = 1;

  const backdropOpacity = $derived(
    Math.max(0, 1 - Math.max(0, position) / 100),
  );

  function resetDrag() {
    tracking = false;
    dragging = false;
  }

  function requestClose() {
    if (open) onClose();
  }

  useLayer("sheet", () => open, requestClose);

  $effect(() => {
    const isOpen = open;
    untrack(() => {
      const version = ++generation;
      clearTimeout(closeTimer);
      cancelAnimationFrame(frame);
      resetDrag();
      if (isOpen) {
        opener =
          performance.now() - activationTime < 250 && activation?.isConnected
            ? activation
            : document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
        visible = true;
        position = reducedMotion.current ? 0 : 100;
        void tick().then(() => {
          if (version !== generation) return;
          shell?.focus({ preventScroll: true });
          frame = requestAnimationFrame(() => {
            frame = requestAnimationFrame(() => {
              if (version === generation) position = 0;
            });
          });
        });
      } else if (visible) {
        position = 100;
        closeTimer = setTimeout(
          () => {
            visible = false;
            const focused = document.activeElement;
            if (
              opener?.isConnected &&
              !detailPanels.open &&
              (focused === document.body ||
                !!(focused && shell?.contains(focused)))
            )
              opener.focus({ preventScroll: true });
            opener = null;
          },
          reducedMotion.current ? 0 : 300,
        );
      }
    });
  });

  $effect(() => {
    if (!open) return;
    const mode = presentation;
    const above = stacked;
    return untrack(() =>
      detailPanels.register(id, () => onClose(), mode, above),
    );
  });

  $effect(() => {
    isPanel;
    untrack(() => {
      resetDrag();
      if (open) position = 0;
    });
  });

  $effect(() => {
    if (!visible || isPanel) return;
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    return () => {
      document.body.style.overflow = previous;
    };
  });

  function begin(
    target: EventTarget | null,
    x: number,
    y: number,
    time: number,
  ) {
    if (!open || isPanel || !(target instanceof HTMLElement)) return;
    fromHandle = !!handle?.contains(target);
    if (
      !fromHandle &&
      target.closest("input, textarea, select, [contenteditable=true]")
    )
      return;
    scrollTargets = [];
    for (
      let node: HTMLElement | null = target;
      node && node !== shell;
      node = node.parentElement
    ) {
      if (
        node.scrollHeight > node.clientHeight &&
        /(auto|scroll)/.test(getComputedStyle(node).overflowY)
      )
        scrollTargets.push(node);
    }
    wasScrolling = scrollTargets.some(node => node.scrollTop > 0);
    dragHeight = shell?.getBoundingClientRect().height ?? 1;
    startX = x;
    startY = y;
    velocity.start(y, time);
    tracking = true;
  }

  function move(x: number, y: number, time: number) {
    if (!tracking) return false;
    const dx = x - startX;
    let dy = y - startY;
    if (!dragging) {
      if (Math.abs(dx) > Math.abs(dy) && Math.abs(dx) > 6) {
        tracking = false;
        return false;
      }
      if (!fromHandle) {
        if (scrollTargets.some(node => node.scrollTop > 0) || dy < 0) {
          wasScrolling = true;
          startY = y;
          velocity.start(y, time);
          return false;
        }
        if (wasScrolling) {
          wasScrolling = false;
          startY = y;
          velocity.start(y, time);
          return false;
        }
      }
      if (Math.abs(dy) < 6) return false;
      dragging = true;
    }
    dy = y - startY;
    position = (rubberBand(dy, dragHeight) / dragHeight) * 100;
    velocity.move(y, time);
    return true;
  }

  function finish(time: number, cancelled = false) {
    if (!tracking) return;
    const height = shell?.getBoundingClientRect().height ?? 1;
    const dismiss =
      dragging &&
      !cancelled &&
      shouldDismiss((position / 100) * height, height, velocity.at(time), 0.3);
    if (dragging) suppressClickUntil = performance.now() + 400;
    resetDrag();
    if (dismiss) requestClose();
    else position = 0;
  }

  function attachGestures(node: HTMLDivElement) {
    const start = (event: TouchEvent) => {
      if (event.touches.length !== 1) {
        finish(event.timeStamp, true);
        return;
      }
      const touch = event.touches[0];
      begin(event.target, touch.clientX, touch.clientY, event.timeStamp);
    };
    const touchmove = (event: TouchEvent) => {
      if (event.touches.length !== 1) return;
      const touch = event.touches[0];
      if (
        move(touch.clientX, touch.clientY, event.timeStamp) &&
        event.cancelable
      )
        event.preventDefault();
    };
    const end = (event: TouchEvent) =>
      finish(event.timeStamp, event.type === "touchcancel");
    const click = (event: MouseEvent) => {
      if (performance.now() < suppressClickUntil) {
        event.preventDefault();
        event.stopPropagation();
      }
    };
    node.addEventListener("click", click, true);
    node.addEventListener("touchstart", start, { passive: true });
    node.addEventListener("touchmove", touchmove, { passive: false });
    node.addEventListener("touchend", end);
    node.addEventListener("touchcancel", end);
    return {
      destroy() {
        node.removeEventListener("touchstart", start);
        node.removeEventListener("touchmove", touchmove);
        node.removeEventListener("touchend", end);
        node.removeEventListener("touchcancel", end);
        node.removeEventListener("click", click, true);
      },
    };
  }

  function onMouseDown(event: MouseEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    begin(event.target, event.clientX, event.clientY, event.timeStamp);
  }

  function onKeydown(event: KeyboardEvent) {
    if (!open) return;
    if (event.key !== "Tab" || isPanel || !shell) return;
    const controls = [
      ...shell.querySelectorAll<HTMLElement>(
        "button, a[href], input, textarea, select, [tabindex]:not([tabindex='-1'])",
      ),
    ].filter(
      node =>
        !node.hasAttribute("disabled") &&
        !node.closest("[inert]") &&
        node.getClientRects().length > 0,
    );
    const first = controls[0];
    const last = controls.at(-1);
    if (
      event.shiftKey &&
      (document.activeElement === first || document.activeElement === shell)
    ) {
      event.preventDefault();
      last?.focus();
    } else if (
      !event.shiftKey &&
      (document.activeElement === last || document.activeElement === shell)
    ) {
      event.preventDefault();
      first?.focus();
    }
  }

  onMount(() => {
    const rememberActivation = (event: MouseEvent) => {
      if (open || !(event.target instanceof Element)) return;
      activation = event.target.closest<HTMLElement>(
        "button, a, [role=button]",
      );
      activationTime = performance.now();
    };
    document.addEventListener("click", rememberActivation, true);
    return () =>
      document.removeEventListener("click", rememberActivation, true);
  });
  onDestroy(() => {
    generation++;
    clearTimeout(closeTimer);
    cancelAnimationFrame(frame);
    if (opener?.isConnected && !detailPanels.open)
      opener.focus({ preventScroll: true });
  });
</script>

<svelte:window
  onkeydown={onKeydown}
  onmousemove={event => move(event.clientX, event.clientY, event.timeStamp)}
  onmouseup={event => finish(event.timeStamp)}
/>

{#if visible}
  <div
    class="sheet-layer"
    class:is-wide={isPanel}
    class:is-docked={detailPanels.placement === "docked"}
    class:is-stacked={stacked}
  >
    <button
      class="backdrop"
      aria-label="Close sheet"
      tabindex="-1"
      style:opacity={backdropOpacity}
      style:transition={dragging ? "none" : undefined}
      onclick={requestClose}
    ></button>
    <div
      bind:this={shell}
      use:attachGestures
      class="sheet-shell"
      class:archive={variant === "archive"}
      class:panel={variant === "panel"}
      class:compact-header={compactHeader}
      class:opaque
      class:dragging
      class:closing={!open}
      role="dialog"
      aria-label={title}
      aria-modal={!isPanel}
      tabindex="-1"
      style:--sheet-position={`${position}%`}
      style:--sheet-max-height={maxHeight}
      style:--floating-panel-top-inset={floatingPanelTopInset}
    >
      <button
        bind:this={handle}
        class="handle"
        aria-label="Close sheet"
        onmousedown={onMouseDown}
        onclick={requestClose}><span></span></button
      >
      <header class="panel-header">
        <h2 class:sr-only={compactHeader}>{title}</h2>
        <button
          class="placement-control"
          aria-label={detailPanels.placement === "docked"
            ? "Float panel over content"
            : "Dock panel beside content"}
          aria-pressed={detailPanels.placement === "docked"}
          onclick={() => detailPanels.togglePlacement()}
        >
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            aria-hidden="true"
            ><rect x="3.5" y="4.5" width="17" height="15" rx="2"></rect><path
              d="M14.5 5v14"
            ></path><path
              d={detailPanels.placement === "docked"
                ? "m9 9-3 3 3 3"
                : "m7 9 3 3-3 3"}
            ></path></svg
          >
          {#if !compactHeader}<span
              >{detailPanels.placement === "docked"
                ? "Docked"
                : "Floating"}</span
            >{/if}
        </button>
        <button
          class="panel-close"
          aria-label="Close panel"
          onclick={requestClose}><Icon icon={close} class="size-5" /></button
        >
      </header>
      <div class="sheet-body">{@render children()}</div>
    </div>
  </div>
{/if}

<style>
  .sheet-layer {
    position: fixed;
    inset: 0;
    z-index: 60;
    pointer-events: none;
  }
  .sheet-layer.is-stacked {
    z-index: 70;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgb(0 0 0 / 0.55);
    pointer-events: auto;
    transition: opacity 300ms ease-out;
  }
  .sheet-shell {
    position: absolute;
    bottom: var(--app-keyboard-inset-height, 0px);
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    max-height: min(
      var(--sheet-max-height),
      calc(
        var(--app-visible-height, 100dvh) - var(--app-safe-area-top, 0px) - 8px
      )
    );
    padding-bottom: max(
      1rem,
      calc(var(--app-safe-area-bottom) - var(--app-keyboard-inset-height, 0px))
    );
    border-radius: 1.5rem 1.5rem 0 0;
    background: rgb(28 25 23 / 0.97);
    color: var(--color-fg-primary, #f4f4f5);
    box-shadow: 0 -8px 30px rgb(0 0 0 / 0.24);
    pointer-events: auto;
    transform: translate3d(0, var(--sheet-position), 0);
    transition: transform 380ms cubic-bezier(0.16, 1, 0.3, 1);
    will-change: transform;
    outline: none;
  }
  .sheet-shell.archive {
    padding-bottom: 0;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-bottom: 0;
    background: rgb(18 18 20 / 0.98);
  }
  .sheet-shell.opaque {
    background: rgb(18 18 20);
  }
  .sheet-shell.panel {
    border: 1px solid var(--nk-hairline);
    border-bottom: 0;
    background: #0e131b;
  }
  .sheet-shell.closing {
    transition-duration: 300ms;
    transition-timing-function: cubic-bezier(0.4, 0, 1, 1);
  }
  .sheet-shell.dragging {
    transition: none;
    user-select: none;
  }
  .handle {
    display: flex;
    flex-shrink: 0;
    justify-content: center;
    align-items: center;
    min-height: 44px;
    width: 100%;
    border: 0;
    background: transparent;
    cursor: grab;
    touch-action: none;
  }
  .sheet-shell.compact-header .handle {
    min-height: 22px;
  }
  .handle span {
    width: 2.5rem;
    height: 0.25rem;
    border-radius: 999px;
    background: rgb(255 255 255 / 0.3);
  }
  .handle:active {
    cursor: grabbing;
  }
  .sheet-body {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior-y: contain;
    scrollbar-width: thin;
    scrollbar-color: rgb(255 255 255 / 0.25) transparent;
  }
  .panel-header {
    display: none;
  }
  button:focus-visible {
    outline: 2px solid var(--color-fg-primary, #f4f4f5);
    outline-offset: -4px;
  }
  @media (min-width: 900px) {
    .is-wide .backdrop,
    .is-wide .handle {
      display: none;
    }
    .is-wide .sheet-shell,
    .is-wide .sheet-shell.archive {
      top: var(--app-safe-area-top, 0px);
      bottom: var(--app-safe-area-bottom, 0px);
      left: auto;
      right: 0;
      width: var(--detail-panel-width, 400px);
      max-height: none;
      padding-bottom: 0;
      border: 0;
      border-left: 1px solid rgb(255 255 255 / 0.1);
      border-radius: 0;
      background: #121214;
      box-shadow: -12px 0 40px rgb(0 0 0 / 0.28);
      transform: translate3d(var(--sheet-position), 0, 0);
    }
    .is-wide.is-docked .sheet-shell {
      box-shadow: none;
    }
    .is-wide:not(.is-docked) .sheet-shell {
      top: calc(
        var(--app-safe-area-top, 0px) + var(--floating-panel-top-inset)
      );
    }
    .is-wide .panel-header {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      padding: 0.75rem 0.75rem 0.75rem 1.25rem;
      border-bottom: 1px solid rgb(255 255 255 / 0.1);
    }
    .is-wide h2 {
      flex: 1;
      margin: 0;
      font-size: 0.95rem;
      font-weight: 500;
    }
    .is-wide .placement-control,
    .is-wide .panel-close {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.4rem;
      min-height: 44px;
      border: 0;
      border-radius: 0.5rem;
      background: transparent;
      color: #d4d4d8;
      cursor: pointer;
    }
    .is-wide .placement-control {
      padding: 0 0.65rem;
      font-size: 0.75rem;
    }
    .is-wide .placement-control svg {
      width: 20px;
      height: 20px;
    }
    .is-wide .panel-close {
      width: 44px;
    }
    .is-wide .compact-header .panel-header {
      position: absolute;
      z-index: 1;
      inset-block-start: 1.125rem;
      inset-inline-end: 0.625rem;
      gap: 0;
      padding: 0;
      border: 0;
    }
    .is-wide .compact-header .placement-control {
      width: 44px;
      padding: 0;
    }
    .is-wide .placement-control:hover,
    .is-wide .panel-close:hover {
      background: rgb(255 255 255 / 0.07);
      color: #fff;
    }
    .is-wide .sheet-body {
      flex: 1;
      padding-top: 0.5rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet-shell,
    .sheet-shell.closing,
    .backdrop {
      transition: none !important;
    }
  }
</style>
