<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { check } from "$icons";
  import type { ChromeStatus } from "./types";

  let {
    status,
    onRetry,
    onReopen,
  }: { status: ChromeStatus; onRetry: () => void; onReopen: () => void } =
    $props();

  const text = $derived(
    status === "saving"
      ? "Saving…"
      : status === "saved"
        ? "Saved"
        : status === "hidden"
          ? "Read only"
          : status === "unavailable"
            ? "Annotations unavailable"
            : "",
  );
</script>

<div class="status" role="status" aria-live="polite" data-chrome-status>
  {#if status === "failed" || status === "stale"}
    <button
      type="button"
      class="retry"
      onclick={status === "failed" ? onRetry : onReopen}
    >
      {status === "failed"
        ? "Couldn't save · Retry"
        : "Changed elsewhere · Reopen"}
    </button>
  {:else if status === "saved"}
    <Icon icon={check} class="size-3.5" /><span>{text}</span>
  {:else if text}
    <span>{text}</span>
  {/if}
</div>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    color: rgb(255 255 255 / 0.72);
    font-size: 0.75rem;
    white-space: nowrap;
    pointer-events: none;
  }

  .status:not(:empty) {
    padding: 0 12px;
    min-height: 28px;
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
    background: #0b0f16;
  }

  .retry {
    pointer-events: auto;
    min-width: 44px;
    min-height: 44px;
    padding: 0 4px;
    color: #fca5a5;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .retry:focus-visible {
    outline: 2px solid var(--nk-cyan);
  }
</style>
