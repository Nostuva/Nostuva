<script lang="ts">
  import { onMount } from "svelte";
  import { dismissable } from "$lib/attachments";
  import {
    autoUpdate,
    computePosition,
    flip,
    offset,
    shift,
  } from "@floating-ui/dom";

  interface Props {
    anchor: HTMLElement;
    label: string;
    heading?: string;
    actions: { label: string; run: () => void; danger?: boolean }[];
    onClose: () => void;
  }

  let { anchor, label, heading, actions, onClose }: Props = $props();
  let menu: HTMLDivElement;

  function dismiss(restoreFocus = false) {
    if (restoreFocus && anchor.isConnected) anchor.focus();
    onClose();
  }

  function handleKeydown(event: KeyboardEvent) {
    const buttons = [...menu.querySelectorAll<HTMLButtonElement>("button")];
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
      event.preventDefault();
      event.stopPropagation();
      const next =
        event.key === "Home"
          ? 0
          : event.key === "End"
            ? buttons.length - 1
            : (index + (event.key === "ArrowDown" ? 1 : -1) + buttons.length) %
              buttons.length;
      buttons[next]?.focus();
    } else if (event.key === "Tab") dismiss();
  }

  onMount(() => {
    menu.showPopover();
    const cleanup = autoUpdate(anchor, menu, () => {
      void computePosition(anchor, menu, {
        strategy: "fixed",
        placement: "bottom-end",
        middleware: [offset(6), flip(), shift({ padding: 12 })],
      }).then(({ x, y }) => {
        menu.style.left = `${x}px`;
        menu.style.top = `${y}px`;
      });
    });
    menu.querySelector<HTMLButtonElement>("button")?.focus();
    return cleanup;
  });
</script>

<div
  bind:this={menu}
  class="note-quick-menu"
  popover="manual"
  role="menu"
  tabindex="-1"
  aria-label={label}
  contenteditable="false"
  onkeydown={handleKeydown}
  {@attach dismissable({
    onDismiss: reason => dismiss(reason === "escape"),
    exclude: () => anchor,
  })}
  ontoggle={event => {
    if (event.newState === "closed") dismiss();
  }}
>
  {#if heading}
    <p class="heading">{heading}</p>
  {/if}
  {#each actions as action (action.label)}
    <button
      type="button"
      role="menuitem"
      class:danger={action.danger}
      onclick={event => {
        event.stopPropagation();
        action.run();
        dismiss(true);
      }}>{action.label}</button
    >
  {/each}
</div>

<style>
  .note-quick-menu {
    position: fixed;
    inset: auto;
    margin: 0;
    min-width: 190px;
    max-width: calc(100vw - 24px);
    padding: 5px;
    border: 1px solid var(--nk-hairline);
    border-radius: var(--nk-radius-card);
    background: var(--nk-base);
    color: rgb(255 255 255 / 0.9);
    box-shadow: var(--nk-shadow-card);
    font: 14px/1.4 var(--font-sans);
  }
  button {
    display: block;
    width: 100%;
    min-height: 44px;
    padding: 10px 12px;
    border-radius: var(--nk-radius-inner);
    text-align: left;
  }
  button:hover,
  button:focus-visible {
    background: var(--nk-surface-hover);
    outline: none;
  }
  .danger {
    color: #fda4af;
  }
  .heading {
    max-width: 320px;
    margin: 0;
    padding: 8px 12px 10px;
    color: var(--nk-cyan-soft);
    font-size: 13.5px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
</style>
