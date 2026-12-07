<script lang="ts">
  import { error as logError } from "@tauri-apps/plugin-log";
  import VoiceWaveform from "$lib/components/VoiceWaveform.svelte";
  import { getVoiceMeta } from "$lib/db/voiceNotes";
  import { memoryStore } from "$lib/memoryStore";
  import type { VoiceMeta } from "$lib/types/voice";
  import { memoryDisplayTitle } from "$lib/utils/memoryTypeLabel";
  import { formatDate } from "$lib/utils/formatDate";
  import { formatDuration, parseWaveform } from "$lib/utils/voice";
  import type { CardProps } from "./registry";
  import MemoryShell from "../cards/MemoryShell.svelte";

  const BARS = 72;

  let { memory, variant = "compact" }: CardProps = $props();

  let meta = $state<VoiceMeta | null>(null);

  const shownMeta = $derived(memory.voice ?? memory.voice_card ?? meta);
  const title = $derived(memoryDisplayTitle(memory));
  const levels = $derived(parseWaveform(shownMeta?.waveform ?? null));
  const duration = $derived(
    shownMeta ? formatDuration(shownMeta.duration_ms) : "",
  );
  const date = $derived.by(() => {
    const raw = memory.date_at ?? memory.created_at;
    if (!raw) return "";
    return formatDate(raw < 1e12 ? raw * 1000 : raw, { year: "always" });
  });

  const store = memoryStore();

  $effect(() => {
    if (memory.voice || memory.voice_card || !store.allows("plainVoiceDetails"))
      return;
    const memoryId = memory.id;
    let cancelled = false;

    getVoiceMeta(memoryId)
      .then(loaded => {
        if (!cancelled) meta = loaded;
      })
      .catch(e => {
        const message = e instanceof Error ? e.message : String(e);
        logError(`Voice card failed to load ${memoryId}: ${message}`);
      });

    return () => {
      cancelled = true;
    };
  });
</script>

<MemoryShell {variant} tone="amber">
  <div class="voice">
    <div class="row">
      <VoiceWaveform
        {levels}
        bars={BARS}
        label="Voice note waveform"
        class="grow"
      />
      <span class="nk-meta duration">{duration}</span>
    </div>
    <div class="text">
      <p class="nk-title truncate">{title}</p>
      {#if date}<p class="nk-meta">{date}</p>{/if}
    </div>
  </div>
</MemoryShell>

<style>
  p {
    margin: 0;
  }

  .voice {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    justify-content: center;
    min-width: 0;
  }

  .row {
    display: flex;
    gap: 10px;
    align-items: center;
    min-width: 0;
  }

  .row :global(.grow) {
    flex: 1;
  }

  .duration {
    flex: none;
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.7);
  }

  .nk-title {
    font-size: 1.0625rem;
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
</style>
