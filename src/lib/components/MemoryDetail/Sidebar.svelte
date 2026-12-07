<script lang="ts">
  import { memoryStore } from "$lib/memoryStore";
  import { sealedText } from "$lib/attachments/sealedText";
  import { goto } from "$app/navigation";
  import { error, info } from "@tauri-apps/plugin-log";
  import { untrack } from "svelte";
  import {
    Icon,
    ModelDownloadBanner,
    SystemTagUI,
    TagManager,
  } from "$components";
  import { enrichMemoryManual } from "$commands";
  import { moveMemoriesToTrash } from "$lib/trash/actions";
  import { trashCopy } from "$lib/trash/copy";
  import { enrichmentStore } from "$runes";
  import { trash } from "$icons";
  import type { MemoryDetailProps } from "$types";

  let {
    memory,
    tags,
    tagMetas,
    autoTags,
    todoMeta,
    persistence,
  }: MemoryDetailProps = $props();

  let title = $derived(memory.title || "");
  let description = $derived(memory.description || "");
  let canEnrich = $derived(memory.type === "image");
  let showDeleteConfirm = $state(false);
  let isDeleting = $state(false);
  let deleteError = $state("");

  const ENRICH_JOB_TYPES = ["color", "embedding", "ocr"] as const;
  let enrichState = $derived(enrichmentStore.getState(memory.id));
  let isEnriching = $derived((enrichState?.active.length ?? 0) > 0);
  let enrichmentErrors = $derived(enrichState?.errors ?? []);
  let currentJob = $derived(
    ENRICH_JOB_TYPES.find(jt => enrichState?.active.includes(jt)) ?? null,
  );

  $effect(() => {
    title;
    description;
    untrack(() => {
      persistence?.schedulePatch({ title, description });
    });
  });

  let plexusCanvas = $state<HTMLCanvasElement | null>(null);

  $effect(() => {
    if (!isEnriching || !plexusCanvas) return;
    return initPlexus(plexusCanvas);
  });

  interface PlexusParticle {
    x: number;
    y: number;
    vx: number;
    vy: number;
    opacity: number;
    size: number;
  }

  function initPlexus(canvas: HTMLCanvasElement): () => void {
    const ctx = canvas.getContext("2d");
    if (!ctx) return () => {};
    const context = ctx;

    const rect = canvas.getBoundingClientRect();
    canvas.width = rect.width;
    canvas.height = rect.height;

    const W = canvas.width;
    const H = canvas.height;
    const count = Math.max(12, Math.floor((W * H) / 650));

    const particles: PlexusParticle[] = Array.from({ length: count }, () => ({
      x: Math.random() * W,
      y: Math.random() * H,
      vx: (Math.random() - 0.5) * 0.45,
      vy: (Math.random() - 0.5) * 0.45,
      opacity: 0.4 + Math.random() * 0.55,
      size: 0.9 + Math.random() * 1.3,
    }));

    const MAX_DIST = 68;
    let rafId: number;

    function tick() {
      const w = canvas.width;
      const h = canvas.height;
      context.clearRect(0, 0, w, h);

      for (let i = 0; i < particles.length; i++) {
        const p = particles[i];
        for (let j = i + 1; j < particles.length; j++) {
          const q = particles[j];
          const dx = p.x - q.x;
          const dy = p.y - q.y;
          const dist = Math.sqrt(dx * dx + dy * dy);
          if (dist < MAX_DIST) {
            const alpha = (1 - dist / MAX_DIST) * 0.28;
            context.beginPath();
            context.moveTo(p.x, p.y);
            context.lineTo(q.x, q.y);
            context.strokeStyle = `rgba(127, 208, 240, ${alpha})`;
            context.lineWidth = 0.65;
            context.stroke();
          }
        }
        context.beginPath();
        context.arc(p.x, p.y, p.size, 0, Math.PI * 2);
        context.fillStyle = `rgba(191, 230, 246, ${p.opacity})`;
        context.fill();

        p.x += p.vx;
        p.y += p.vy;
        if (p.x <= 0 || p.x >= w) p.vx = -p.vx;
        if (p.y <= 0 || p.y >= h) p.vy = -p.vy;
        p.x = Math.max(0, Math.min(w, p.x));
        p.y = Math.max(0, Math.min(h, p.y));
      }

      rafId = requestAnimationFrame(tick);
    }

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }

  async function handleEnrich() {
    if (enrichmentStore.isEnriching(memory.id) || !canEnrich) return;
    const jobTypes = ["color", "embedding", "ocr", "vlm_tagging"];
    enrichmentStore.startEnrichment(memory.id, jobTypes);
    try {
      await enrichMemoryManual(memory.id, jobTypes);
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      error(
        `Enrichment failed for [${memory.id}] (${message.length} error characters; details in job state)`,
      );
    }
  }

  async function handleDelete() {
    if (isDeleting) return;

    isDeleting = true;
    deleteError = "";

    try {
      info(`Deleting memory [${memory.id}]`);
      await persistence?.flushNow();
      persistence?.discardPendingChanges();
      await moveMemoriesToTrash([memory.id]);
      await goto("/");
    } catch (e) {
      const message = e instanceof Error ? e.message : "Unknown delete error";
      deleteError = trashCopy.moveToTrash.bulkError(1);
      error(`Failed to delete memory [${memory.id}]: ${message}`);
      isDeleting = false;
      return;
    }

    isDeleting = false;
  }

  const store = memoryStore();
  const spelling = store.allows("systemSpelling");
</script>

<aside class="flex h-full w-full flex-col gap-5 p-5">
  <textarea
    spellcheck={spelling ? undefined : false}
    {@attach sealedText(!spelling)}
    id="title"
    placeholder="Title"
    bind:value={title}
    maxlength={35}
    rows={2}
    class="field-sizing-content w-full resize-none border-none bg-transparent p-0 font-serif text-2xl text-white/90 placeholder-white/50 transition-colors duration-300 focus:outline-none"
  ></textarea>

  {#if isEnriching}
    <div
      class="relative overflow-hidden rounded-xl border border-(--nk-cyan)/20 bg-(--nk-cyan)/5"
      style="height: 96px; animation: synapse-fire 300ms ease-out both;"
    >
      <canvas bind:this={plexusCanvas} class="absolute inset-0 size-full"
      ></canvas>
      <div
        class="pointer-events-none absolute inset-x-0 bottom-0 h-12 bg-linear-to-t from-[rgba(6,8,12,0.5)] to-transparent"
      ></div>
      <div
        class="pointer-events-none absolute inset-0 flex flex-col justify-end px-3.5 pb-3"
      >
        <p
          class="text-[10px] font-medium tracking-widest text-(--nk-cyan-soft)/60 uppercase"
        >
          Processing
        </p>
        <div class="mt-1.5 flex items-center gap-4">
          {#each ENRICH_JOB_TYPES as jt (jt)}
            {@const done = enrichState?.completed.includes(jt) ?? false}
            {@const active = !done && jt === currentJob}
            <span
              class="flex items-center gap-1.5 text-[10px] transition-colors duration-300 {done
                ? 'text-emerald-400/65'
                : active
                  ? 'text-(--nk-cyan-soft)/90'
                  : 'text-white/50'}"
            >
              {#if done}
                <span class="leading-none text-emerald-400/75">✓</span>
              {:else if active}
                <span
                  class="inline-block size-1.5 rounded-full bg-(--nk-cyan)/80"
                  style="animation: dot-breathe 1.2s ease-in-out infinite;"
                ></span>
              {:else}
                <span class="inline-block size-1.5 rounded-full bg-white/15"
                ></span>
              {/if}
              {jt}
            </span>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  {#if tags.includes("todo") || tags.includes("reminder")}
    <section class="space-y-3">
      <SystemTagUI memoryId={memory.id} {tags} {todoMeta} />
    </section>
  {/if}

  <TagManager
    memoryId={memory.id}
    {tags}
    {tagMetas}
    {autoTags}
    colors={memory.colors}
    onEnrich={handleEnrich}
    {canEnrich}
  />

  <ModelDownloadBanner variant="inline" />

  {#if enrichmentErrors.length > 0}
    <div class="space-y-1.5">
      {#each enrichmentErrors as err (err.jobType)}
        <div
          class="flex items-start gap-2.5 rounded-xl border border-red-500/20 bg-red-500/8 px-3 py-2.5"
          style="animation: synapse-fire 250ms ease-out both;"
        >
          <span class="mt-0.5 shrink-0 text-red-400/80">&#9888;</span>
          <div class="min-w-0 flex-1">
            <p class="text-xs font-medium text-red-300/90 capitalize">
              {err.jobType} failed
            </p>
            <p class="wrap-break-words mt-0.5 text-xs text-red-300/55">
              {err.error}
            </p>
          </div>
          <button
            onclick={() => enrichmentStore.dismissError(memory.id, err.jobType)}
            class="shrink-0 text-sm leading-none text-red-400/40 transition-colors hover:text-red-400/80"
            aria-label="Dismiss">&times;</button
          >
        </div>
      {/each}
    </div>
  {/if}

  <textarea
    spellcheck={spelling ? undefined : false}
    {@attach sealedText(!spelling)}
    id="description"
    placeholder="Write a description…"
    bind:value={description}
    rows="8"
    class="resize-none rounded-xl border border-white/6 bg-white/2 px-3.5 py-3 text-sm text-white/75 placeholder-white/50 transition-all duration-400 focus:border-(--nk-cyan)/25 focus:shadow-[0_0_16px_rgba(127,208,240,0.06)] focus:outline-none"
  ></textarea>

  <section
    class="mt-auto space-y-3 rounded-2xl border border-red-500/10 bg-red-500/5 p-4"
  >
    <div class="space-y-1">
      <h3 class="text-sm font-medium text-white/75">
        {trashCopy.moveToTrash.heading}
      </h3>
      <p class="text-xs leading-5 text-white/50">
        {trashCopy.moveToTrash.helper}
      </p>
    </div>

    {#if deleteError}
      <p class="text-xs text-red-300/80">{deleteError}</p>
    {/if}

    {#if showDeleteConfirm}
      <div class="space-y-2">
        <p class="text-xs text-white/50">
          {trashCopy.moveToTrash.question}
        </p>
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => {
              showDeleteConfirm = false;
              deleteError = "";
            }}
            disabled={isDeleting}
            class="rounded-xl border border-white/10 px-3 py-2 text-xs font-medium text-white/55 transition-colors hover:border-white/20 hover:text-white/80 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={handleDelete}
            disabled={isDeleting}
            class="inline-flex items-center gap-2 rounded-xl border border-red-400/25 bg-red-500/12 px-3 py-2 text-xs font-medium text-red-200 transition-colors hover:bg-red-500/18 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Icon icon={trash} class="size-3.5" />
            {isDeleting
              ? trashCopy.moveToTrash.busy
              : trashCopy.moveToTrash.confirm}
          </button>
        </div>
      </div>
    {:else}
      <button
        type="button"
        onclick={() => (showDeleteConfirm = true)}
        class="inline-flex items-center gap-2 self-start rounded-xl border border-red-400/20 bg-red-500/8 px-3 py-2 text-xs font-medium text-red-200 transition-colors hover:bg-red-500/14"
      >
        <Icon icon={trash} class="size-3.5" />
        Delete memory
      </button>
    {/if}
  </section>
</aside>
