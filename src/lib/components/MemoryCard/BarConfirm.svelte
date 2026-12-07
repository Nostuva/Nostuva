<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { trash } from "$icons";
  import { dismissable, keepOnScreen } from "$lib/attachments";
  import { trashCopy } from "$lib/trash/copy";
  import { noticeKeepout } from "$lib/utils/noticePlacement";

  let {
    id,
    label,
    trigger,
    iconOnly = false,
    placement = "above",
    question,
    line,
    confirmLabel,
    busyLabel,
    errorText,
    onConfirm,
  }: {
    id: string;
    label: string;
    trigger: Snippet;
    iconOnly?: boolean;
    placement?: "above" | "below";
    question?: string;
    line: string;
    confirmLabel: string;
    busyLabel: string;
    errorText: () => string;
    onConfirm: () => Promise<void>;
  } = $props();

  let open = $state(false);
  let busy = $state(false);
  let failure = $state("");

  function dismiss() {
    if (busy) return;
    open = false;
    failure = "";
  }

  async function confirm() {
    if (busy) return;
    busy = true;
    failure = "";
    try {
      await onConfirm();
      open = false;
    } catch {
      failure = errorText();
    } finally {
      busy = false;
    }
  }
</script>

<div class="relative">
  <button
    id="{id}-trigger"
    type="button"
    onclick={() => (open ? dismiss() : (open = true))}
    aria-label={label}
    aria-expanded={open}
    aria-haspopup="menu"
    class={["bar-button", iconOnly && "bar-icon"]}
  >
    {@render trigger()}
  </button>

  {#if open}
    <div
      {@attach noticeKeepout}
      {@attach dismissable({
        onDismiss: dismiss,
        exclude: [`#${id}-trigger`],
      })}
      {@attach keepOnScreen(() => document.getElementById(`${id}-trigger`))}
      id="{id}-menu"
      class={["confirm-menu", placement === "below" && "below"]}
      role="menu"
      tabindex="-1"
    >
      {#if failure}
        <p class="menu-error">{failure}</p>
        <button
          type="button"
          role="menuitem"
          class="menu-item"
          onclick={dismiss}
        >
          Close
        </button>
      {:else}
        {#if question}
          <p class="menu-question">{question}</p>
        {/if}
        <p class="menu-line">{line}</p>
        <button
          type="button"
          role="menuitem"
          class="menu-item"
          onclick={dismiss}
          disabled={busy}
        >
          {trashCopy.confirm.cancel}
        </button>
        <button
          type="button"
          role="menuitem"
          class="menu-item menu-item-danger"
          onclick={confirm}
          disabled={busy}
        >
          <Icon icon={trash} class="size-3.5" />
          <span>{busy ? busyLabel : confirmLabel}</span>
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .confirm-menu {
    position: absolute;
    right: 0;
    bottom: calc(100% + 0.5rem);
    z-index: 60;
    width: max-content;
    max-width: min(18rem, calc(100vw - 1.5rem));
    min-width: 10rem;
    padding: 0.25rem;
    background: var(--nk-base);
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.875rem;
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.55);
  }

  .confirm-menu.below {
    top: calc(100% + 0.5rem);
    bottom: auto;
  }

  .menu-error,
  .menu-question,
  .menu-line {
    padding: 0.4rem 0.6rem;
    font-size: 0.8rem;
  }

  .menu-error {
    color: rgba(252, 165, 165, 0.9);
  }

  .menu-question {
    padding-bottom: 0;
    color: rgba(255, 255, 255, 0.85);
  }

  .menu-line {
    color: rgba(255, 255, 255, 0.55);
  }

  .menu-item {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    min-height: 2.5rem;
    padding: 0 0.75rem;
    border-radius: 0.625rem;
    font-size: 0.875rem;
    color: rgba(255, 255, 255, 0.6);
    text-align: left;
    transition:
      background 140ms,
      color 140ms;
  }

  @media (pointer: coarse) {
    .menu-item {
      min-height: 2.75rem;
    }
  }

  .menu-item:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.9);
  }

  .menu-item:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .menu-item-danger {
    color: rgba(252, 165, 165, 0.8);
  }

  .menu-item-danger:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.1);
    color: rgb(254, 202, 202);
  }
</style>
