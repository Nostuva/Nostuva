<script lang="ts">
  import { Icon } from "$components";
  import { arrowLeft, bookmark } from "$icons";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { icons } from "./dock/icons";

  interface Props {
    variant: "row" | "bar";
    title?: string;
    isPinned: boolean;
    isPinning: boolean;
    panelOpen?: boolean;
    backHref: string;
    titleVisible?: boolean;
    onBack: (event: MouseEvent) => void;
    onTogglePin: () => void;
    onHideHeader: () => void;
    onOpenPanel: () => void;
    onTitle?: () => void;
  }

  let {
    variant,
    title = "",
    isPinned,
    isPinning,
    panelOpen = false,
    backHref,
    titleVisible = true,
    onBack,
    onTogglePin,
    onHideHeader,
    onOpenPanel,
    onTitle,
  }: Props = $props();
</script>

<div
  class="note-bar"
  class:overlay={variant === "bar"}
  data-tauri-drag-region={variant === "bar" && overlayTitlebar
    ? true
    : undefined}
>
  <a
    href={backHref}
    onclick={onBack}
    class="control back"
    aria-label="Back"
    draggable="false"
  >
    <Icon icon={arrowLeft} class="size-6" />
  </a>
  {#if variant === "bar"}
    <button
      type="button"
      class="title"
      class:faded={!titleVisible}
      class:untitled={!title}
      aria-label={title ? `Edit title: ${title}` : "Add a title"}
      onclick={onTitle}
    >
      {title || "Untitled"}
    </button>
  {:else}
    <span
      class="spacer"
      data-tauri-drag-region={overlayTitlebar ? true : undefined}
    ></span>
  {/if}
  <button
    type="button"
    class="control hide-header"
    onmousedown={event => event.preventDefault()}
    onclick={onHideHeader}
    aria-label="Hide header"
  >
    {@html icons.headerShown}
  </button>
  <button
    type="button"
    class="control pin"
    class:pinned={isPinned}
    onclick={onTogglePin}
    disabled={isPinning}
    aria-label={isPinned ? "Unpin" : "Pin"}
    aria-pressed={isPinned}
  >
    <Icon icon={bookmark} class="size-5" />
  </button>
  <button
    type="button"
    class="control open-panel"
    class:open={panelOpen}
    onmousedown={event => event.preventDefault()}
    onclick={onOpenPanel}
    aria-label="Note panel"
    aria-pressed={panelOpen}
  >
    {@html icons.panelRight}
  </button>
</div>

<style>
  .note-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    width: 100%;
    height: var(--note-bar-h, 44px);
    padding-inline: var(--note-gutter, 8px);
    -webkit-user-select: none;
    user-select: none;
  }

  .note-bar.overlay {
    padding-left: calc(var(--note-gutter, 8px) + var(--note-bar-lead, 0px));
  }

  .control {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    color: rgb(255 255 255 / 0.6);
    -webkit-tap-highlight-color: transparent;
  }

  .control:active:not(:disabled) {
    background: rgb(255 255 255 / 0.08);
    color: rgb(255 255 255 / 0.9);
  }

  .control:focus-visible,
  .title:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .hide-header :global(svg),
  .open-panel :global(svg) {
    width: 20px;
    height: 20px;
    pointer-events: none;
  }

  .control:disabled {
    opacity: 0.5;
  }

  .pin.pinned {
    color: var(--nk-amber);
  }

  .open-panel.open,
  .open-panel.open:active {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  @media (hover: hover) {
    .control:hover:not(:disabled) {
      color: rgb(255 255 255 / 0.9);
    }
    .pin.pinned:hover:not(:disabled) {
      color: var(--nk-amber);
    }
  }

  .spacer {
    flex: 1 1 auto;
  }

  .title {
    flex: 1 1 auto;
    min-width: 0;
    height: 44px;
    padding: 0 8px;
    overflow: hidden;
    border-radius: 10px;
    color: rgb(255 255 255 / 0.88);
    font-family: var(--font-serif);
    font-size: 1.0625rem;
    font-weight: 500;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    opacity: var(--bar-title, 1);
    -webkit-tap-highlight-color: transparent;
  }

  .title.untitled {
    color: rgb(255 255 255 / 0.5);
  }

  .title.faded {
    opacity: calc(var(--bar-title, 1) * 0.6);
  }
</style>
