<script lang="ts">
  import { onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { invalidate } from "$app/navigation";
  import { memoryStore } from "$lib/memoryStore";
  import { modelDownloads, notice } from "$runes";
  import {
    enrichMemoryManual,
    imageAnalysisDetails,
    type ImageAnalysisStep,
  } from "$lib/commands/signals";
  import { analysisAvailability } from "$lib/settings/analysisAvailability.svelte";
  import { enrichmentSettings } from "$lib/settings/enrichmentSettings.svelte";
  import { detailDate } from "./infoMetadata";
  import CloudDescription from "./CloudDescription.svelte";

  let {
    memoryId,
    onText,
  }: {
    memoryId: string;
    onText: (memoryId: string, value: string | null) => void;
  } = $props();
  const store = memoryStore();
  const labels = [
    { id: "color", label: "Colours" },
    { id: "ocr", label: "Text in the picture" },
    { id: "embedding", label: "Search by meaning" },
    { id: "vlm_tagging", label: "Automatic tags" },
  ];
  const shown = $derived(
    labels.filter(
      step =>
        step.id !== "vlm_tagging" ||
        enrichmentSettings.value.cloud_ai.photos.enabled,
    ),
  );
  const available = $derived(
    shown.filter(step => {
      if (step.id === "vlm_tagging")
        return enrichmentSettings.value.cloud_ai.photos.enabled;
      const enabled = enrichmentSettings.value.enabled_producers;
      return enabled.length === 0 || enabled.includes(step.id);
    }),
  );
  let details = $state<ImageAnalysisStep[]>([]);
  let requested = $state<string[]>([]);
  let fetching = $state(true);
  let request = 0;
  let closed = false;
  const busy = $derived(
    requested.length > 0 ||
      details.some(step => ["pending", "running"].includes(step.status)),
  );
  const failed = $derived(
    shown.filter(step =>
      details.some(row => row.job_type === step.id && row.status === "failed"),
    ).length,
  );
  const running = $derived(
    shown.findIndex(step =>
      details.some(row => row.job_type === step.id && row.status === "running"),
    ),
  );
  const finished = $derived(
    Math.max(
      0,
      ...shown.map(
        step =>
          details.find(row => row.job_type === step.id)?.completed_at ?? 0,
      ),
    ),
  );

  async function refresh() {
    if (!store.allows("analysis")) return;
    const current = ++request;
    try {
      const result = await imageAnalysisDetails(memoryId);
      if (current !== request || closed) return;
      details = result.steps;
      onText(memoryId, result.text);
    } catch {
      if (!closed && fetching) notice.error("Couldn't read image analysis");
    } finally {
      if (current === request && !closed) fetching = false;
    }
  }

  onMount(() => {
    const listeners: UnlistenFn[] = [];
    for (const name of ["enrichment:running", "enrichment:progress"]) {
      void listen<{ memory_id: string }>(name, ({ payload }) => {
        if (payload.memory_id === memoryId) void refresh();
      }).then(unlisten => (closed ? unlisten() : listeners.push(unlisten)));
    }
    void listen("enrichment:cloud-paused", () => {
      void enrichmentSettings.reload();
    }).then(unlisten => (closed ? unlisten() : listeners.push(unlisten)));
    void refresh();
    void analysisAvailability.load();
    void enrichmentSettings.reload();
    void modelDownloads.refreshStatus();
    return () => {
      closed = true;
      for (const unlisten of listeners) unlisten();
    };
  });

  async function run(jobs: string[]) {
    if (!store.allows("analysis") || !jobs.length || requested.length) return;
    requested = jobs;
    try {
      await enrichMemoryManual(memoryId, jobs);
      await Promise.all([store.refresh(memoryId), invalidate("memories:list")]);
    } catch {
      if (!closed) notice.error("Couldn't start image analysis");
    } finally {
      requested = [];
      await refresh();
    }
  }

  function reason(message: string | null | undefined, id: string) {
    const error = message?.toLowerCase() ?? "";
    if (error.includes("timed out"))
      return "This step took too long. Retry runs only this step.";
    if (
      error.includes("model") &&
      (error.includes("missing") || error.includes("not found"))
    )
      return "This step needs its model from the Analysis place.";
    if (id === "ocr")
      return "The text reader stopped before it finished. Retry runs only this step.";
    if (id === "vlm_tagging")
      return "Automatic tags could not be read. Check the cloud tagging settings and try again.";
    return "This step stopped before it finished. Retry runs only this step.";
  }
</script>

<section class="detail-section" aria-label="Analysis">
  <h2>
    Analysis
    <span class="detail-note">
      {#if running >= 0}Step {running + 1} of {shown.length}
      {:else if failed}{failed} {failed === 1 ? "step" : "steps"} failed
      {:else if finished && !busy}Finished {detailDate(finished, false)}{/if}
    </span>
  </h2>
  <div class="detail-rows" aria-live="polite">
    {#each shown as step (step.id)}
      {@const row = details.find(job => job.job_type === step.id)}
      {@const status = row?.status}
      <div class="detail-row relative">
        <span>{step.label}</span>
        {#if status === "running"}
          <span
            class="inline-flex items-center gap-2 text-[12.5px] text-(--nk-cyan-soft)"
          >
            <span
              class="size-1.5 rounded-full bg-current motion-safe:animate-pulse"
            ></span>{step.id === "ocr" ? "Reading" : "Running"}
          </span>
          <div
            class="absolute -bottom-px left-0 h-0.5 w-[42%] bg-(--nk-cyan)"
            aria-hidden="true"
          ></div>
        {:else if status === "failed" && !requested.includes(step.id)}
          <span class="flex items-center gap-2 text-[12.5px] text-red-300">
            <span class="size-1.5 rounded-full bg-current"></span>Failed
            <button
              type="button"
              class="detail-link"
              disabled={!analysisAvailability.enabled ||
                requested.length > 0 ||
                !available.some(option => option.id === step.id)}
              onclick={() => run([step.id])}>Retry</button
            >
          </span>
        {:else}
          <span class="detail-note"
            >{status === "completed" && !requested.includes(step.id)
              ? "Done"
              : "Waiting"}</span
          >
        {/if}
      </div>
      {#if status === "failed" && !requested.includes(step.id)}
        <p class="pb-2 text-xs text-red-300/80">
          {reason(row?.error, step.id)}
        </p>
      {/if}
    {/each}
  </div>
  <CloudDescription {memoryId} />
  {#if modelDownloads.missingFiles > 0}
    <p class="detail-note py-2">
      Some models are missing. <a
        class="text-(--nk-cyan) underline"
        href="/settings/analysis#on-device-models">Open Analysis</a
      >
    </p>
  {:else if analysisAvailability.off}
    <p class="detail-note py-2">Analysis is off in this dev build.</p>
  {/if}
  <div class="detail-actions">
    <button
      type="button"
      class="detail-ghost"
      disabled={fetching ||
        busy ||
        !analysisAvailability.enabled ||
        !available.length}
      onclick={() => run(available.map(step => step.id))}
      >{busy ? "Analysing…" : "Analyse again"}</button
    >
  </div>
</section>
