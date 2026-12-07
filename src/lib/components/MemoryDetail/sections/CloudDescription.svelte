<script lang="ts">
  import { onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { memoryStore } from "$lib/memoryStore";
  import { notice } from "$runes";
  import {
    cloudDescription,
    removeCloudDescription,
    type CloudDescription,
  } from "$lib/commands/signals";
  import { enrichmentSettings } from "$lib/settings/enrichmentSettings.svelte";

  let {
    memoryId,
    standalone = false,
  }: {
    memoryId: string;
    /** Render as an info-sheet section, for kinds without an Analysis section. */
    standalone?: boolean;
  } = $props();
  const store = memoryStore();
  let current = $state<CloudDescription | null>(null);
  let closed = false;
  const paused = $derived(
    current?.waiting ? enrichmentSettings.cloudPause : null,
  );

  async function refresh() {
    // A protected memory never asks for cloud analysis, so the section stays hidden.
    if (!store.allows("analysis")) return;
    try {
      const next = await cloudDescription(memoryId);
      if (closed) return;
      current = next;
      if (next.waiting) void enrichmentSettings.reload();
    } catch {
      // The section stays empty; nothing here is the person's own data.
    }
  }

  onMount(() => {
    const listeners: UnlistenFn[] = [];
    for (const name of ["enrichment:progress", "enrichment:cloud-paused"]) {
      void listen<{ memory_id?: string }>(name, ({ payload }) => {
        if (!payload?.memory_id || payload.memory_id === memoryId)
          void refresh();
      }).then(unlisten => (closed ? unlisten() : listeners.push(unlisten)));
    }
    void refresh();
    return () => {
      closed = true;
      for (const unlisten of listeners) unlisten();
    };
  });

  /** OpenRouter errors arrive as JSON; show only their message. */
  function readableFailure(error: string) {
    const start = error.indexOf("{");
    let message = error;
    try {
      if (start >= 0)
        message = JSON.parse(error.slice(start))?.error?.message ?? error;
    } catch {
      // Not JSON: show the text as it is.
    }
    return String(message).slice(0, 200);
  }

  async function remove() {
    if (!store.allows("analysis")) return;
    try {
      await removeCloudDescription(memoryId);
      if (current) current = { ...current, text: null };
      notice.silent("Description removed");
    } catch {
      notice.error("Couldn't remove the description");
    }
  }
</script>

{#snippet body()}
  {#if current?.text}
    <div class="detail-rule border-t border-white/7 py-2.5">
      <p class="text-[13.5px] text-white/50">Description from cloud AI</p>
      <p class="mt-1 text-[14px] leading-relaxed text-(--nk-paper)/85">
        {current.text}
      </p>
      <div class="mt-1.5 flex items-center justify-between gap-3">
        <span class="detail-note truncate text-xs text-white/50"
          >{current.model}</span
        >
        <button
          type="button"
          class="detail-link min-h-11 text-[13px] text-(--nk-cyan)"
          disabled={!store.allows("analysis")}
          onclick={remove}>Remove</button
        >
      </div>
    </div>
  {/if}
  {#if current?.failed && !current.text && !current.waiting}
    <p class="detail-note py-2 text-xs text-white/50" role="status">
      Cloud AI couldn't describe this: {readableFailure(current.failed)}
    </p>
  {/if}
  {#if paused}
    <p class="detail-note py-2 text-xs text-white/50" role="status">
      {paused}
    </p>
  {/if}
{/snippet}

{#if standalone}
  {#if current?.text || paused || current?.failed}
    <section class="detail-section" aria-label="Cloud AI">
      <h2>Cloud AI</h2>
      {@render body()}
    </section>
  {/if}
{:else}
  {@render body()}
{/if}
