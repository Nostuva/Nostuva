<script lang="ts">
  import { onMount } from "svelte";
  import { appStatus, modelDownloads, networkStore } from "$runes";
  import { WAITING_FOR_WIFI } from "$lib/network/copy";
  import UseMobileDataButton from "./UseMobileDataButton.svelte";

  let { variant = "inline" }: { variant?: "inline" } = $props();

  let progressPercent = $derived.by(() => {
    const progress = modelDownloads.progress;
    if (progress?.total_bytes == null || progress.total_bytes === 0)
      return null;
    return Math.round((progress.bytes_written / progress.total_bytes) * 100);
  });

  let waiting = $derived(networkStore.isWaiting("modelDownload"));

  let shouldShow = $derived(appStatus.modelBannerVisible);

  let statusText = $derived.by(() => {
    if (waiting) return WAITING_FOR_WIFI;

    if (modelDownloads.isDownloading && modelDownloads.progress) {
      return progressPercent === null
        ? `Downloading ${modelDownloads.progress.file}`
        : `Downloading ${modelDownloads.progress.file} (${progressPercent}%)`;
    }

    if (modelDownloads.error && modelDownloads.progress) {
      return `Paused at ${modelDownloads.progress.file}${progressPercent === null ? "" : ` (${progressPercent}%)`}. Tap Retry, or come back to the app.`;
    }
    if (modelDownloads.error) return modelDownloads.error;

    if (appStatus.modelFilesNeeded > 0) {
      return `${appStatus.modelFilesNeeded} file${appStatus.modelFilesNeeded === 1 ? "" : "s"} to download`;
    }

    return "Models ready";
  });

  onMount(() => {
    void modelDownloads.init();
  });
</script>

{#if shouldShow}
  <section
    class="flex w-full items-center gap-3 rounded-2xl border border-white/8 bg-(--nk-surface-sheet)/90 p-3.5 shadow-2xl shadow-black/20 backdrop-blur-xl"
    data-variant={variant}
    aria-live="polite"
  >
    <div
      class="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-full border border-(--nk-cyan-soft)/15 bg-(--nk-cyan)/10 text-(--nk-cyan-soft)/80"
      aria-hidden="true"
    >
      <svg
        class="size-4"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.8"
      >
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          d="M12 3v3m0 12v3m9-9h-3M6 12H3m14.95-5.95-2.12 2.12M8.17 15.83l-2.12 2.12m0-11.9 2.12 2.12m7.66 7.66 2.12 2.12"
        />
      </svg>
    </div>

    <div class="min-w-0 flex-1">
      <div class="flex items-center justify-between gap-3">
        <div class="min-w-0">
          <h2 class="text-sm font-medium text-white/80">
            Add on-device AI for better tags
          </h2>
          <p
            class={[
              "mt-1 truncate text-xs leading-5",
              modelDownloads.error ? "text-red-300/75" : "text-white/50",
            ]}
          >
            {statusText}
          </p>
        </div>

        {#if waiting}
          <UseMobileDataButton kind="modelDownload" />
        {:else}
          <button
            type="button"
            onclick={() => modelDownloads.downloadModels()}
            disabled={modelDownloads.isDownloading}
            class="shrink-0 rounded-xl border border-(--nk-cyan-soft)/20 bg-(--nk-cyan)/12 px-3 py-2 text-xs font-medium text-(--nk-cyan-soft)/85 transition-colors hover:bg-(--nk-cyan)/18 disabled:cursor-wait disabled:opacity-55"
          >
            {modelDownloads.isDownloading
              ? "Downloading"
              : modelDownloads.error
                ? "Retry"
                : "Download"}
          </button>
        {/if}
      </div>

      {#if modelDownloads.progress?.total_bytes !== null && progressPercent !== null}
        <div class="mt-3 h-1 overflow-hidden rounded-full bg-white/8">
          <div
            class="h-full rounded-full bg-(--nk-cyan-soft)/70 transition-[width] duration-200"
            style="width: {progressPercent}%"
          ></div>
        </div>
      {/if}
    </div>
  </section>
{/if}
