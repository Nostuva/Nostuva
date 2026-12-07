<script lang="ts">
  import { modelDownloads, networkStore } from "$runes";
  import { activity } from "$lib/runes/activity.svelte";
  import type { StatusNeed } from "$lib/settings/needs";
  import UseMobileDataButton from "$lib/components/UseMobileDataButton.svelte";

  let { need, onFix }: { need: StatusNeed; onFix: (need: StatusNeed) => void } =
    $props();

  const sentence = $derived(need.sentence.replaceAll("-", "\u2011"));
  const downloading = $derived(
    need.id === "models" && modelDownloads.isDownloading,
  );
  const waiting = $derived(
    need.id === "models" && networkStore.isWaiting("modelDownload"),
  );
  const progress = $derived(
    downloading
      ? (activity.work.find(job => job.id === "models")?.progress ?? null)
      : null,
  );
  const status = $derived(
    waiting
      ? "Waiting for Wi-Fi"
      : downloading
        ? "Downloading on-device models"
        : need.id === "models" && modelDownloads.error
          ? "The download stopped"
          : "",
  );
</script>

<li class="need" data-need-row={need.id} data-focus-row tabindex="-1">
  <div class="text">
    <p class="sentence">{sentence}</p>
    {#if status}<p class="status">{status}</p>{/if}
  </div>
  {#if waiting}
    <UseMobileDataButton kind="modelDownload" />
  {:else}
    <button
      type="button"
      class="fix"
      aria-disabled={downloading}
      onclick={() => !downloading && onFix(need)}
      >{downloading
        ? "Downloading"
        : need.id === "models" && modelDownloads.error
          ? "Retry"
          : need.action}</button
    >
  {/if}
  {#if progress !== null}
    <span class="bar" style:--progress={`${progress * 100}%`}></span>
  {/if}
</li>

<style>
  .need {
    outline: none;
    position: relative;
    display: flex;
    height: var(--lotus-need);
    list-style: none;
    align-items: center;
    gap: 12px;
    padding: 0 4px 0 12px;
  }

  .need:focus-visible {
    border-radius: 12px;
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .text {
    min-width: 0;
    flex: 1;
  }

  .sentence {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    text-wrap: balance;
    font-size: 14px;
    line-height: 19px;
    color: rgb(255 255 255 / 0.9);
  }

  .status {
    margin-top: 2px;
    font-size: 12px;
    line-height: 16px;
    color: rgb(255 255 255 / 0.62);
  }

  .fix {
    display: inline-flex;
    min-height: 44px;
    flex: none;
    align-items: center;
    border-radius: 9999px;
    padding: 0 12px;
    font-size: 14px;
    color: var(--nk-cyan);
  }

  @media (hover: hover) {
    .fix:hover:not([aria-disabled="true"]) {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .fix:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .fix[aria-disabled="true"] {
    color: rgb(255 255 255 / 0.5);
  }

  .bar {
    position: absolute;
    right: 12px;
    bottom: 0;
    left: 12px;
    height: 2px;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.08);
  }

  .bar::after {
    display: block;
    width: var(--progress);
    height: 100%;
    border-radius: inherit;
    background: var(--nk-cyan);
    content: "";
  }
</style>
