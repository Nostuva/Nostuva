<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { onDestroy } from "svelte";
  import { invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { type } from "@tauri-apps/plugin-os";
  import Icon from "$lib/components/Icon.svelte";
  import TagManager from "$lib/components/TagManager.svelte";
  import VoiceWaveform from "$lib/components/VoiceWaveform.svelte";
  import { pause, play } from "$lib/assets/icons";
  import { getVoiceMeta } from "$lib/db/voiceNotes";
  import type { MemoryDetailProps } from "$lib/types";
  import type { VoiceMeta } from "$lib/types/voice";
  import { memoryStore } from "$lib/memoryStore";
  import { isSealed } from "$lib/utils/sealedAttachment";
  import { formatDuration, parseWaveform } from "$lib/utils/voice";

  const WAVEFORM_BARS = 96;
  const eagerPlayback = type() === "windows";

  import type { PlaybackFacts } from "./sections/infoMetadata";

  let {
    memory,
    tags,
    tagMetas,
    persistence,
    peek = false,
    onPlaybackFacts,
  }: MemoryDetailProps & {
    peek?: boolean;
    onPlaybackFacts?: (facts: PlaybackFacts) => void;
  } = $props();

  const store = memoryStore();
  let meta = $state<VoiceMeta | null>(null);
  let audio: HTMLAudioElement | undefined = $state();
  let playing = $state(false);
  let currentMs = $state(0);
  let measuredMs = $state(0);
  let playbackFailed = $state(false);
  let playbackReady = $state(false);
  let title = $derived(memory.title || "");

  const sealed = $derived(isSealed(memory.attachments?.[0]));
  const attachmentId = $derived(
    sealed || peek ? undefined : memory.attachments?.[0]?.id,
  );
  let src = $state<string | undefined>();
  const levels = $derived(parseWaveform(meta?.waveform ?? null));
  const totalMs = $derived(meta?.duration_ms || measuredMs);
  $effect(() => {
    onPlaybackFacts?.({
      memoryId: memory.id,
      duration: totalMs || NaN,
      width: 0,
      height: 0,
      voiceSource: meta?.source,
      voiceCodec: meta?.codec,
    });
  });
  const progress = $derived(totalMs > 0 ? Math.min(1, currentMs / totalMs) : 0);

  $effect(() => {
    if (memory.voice || !store.allows("plainVoiceDetails")) {
      meta = memory.voice ?? null;
      return;
    }
    const memoryId = memory.id;
    let cancelled = false;
    getVoiceMeta(memoryId)
      .then(loaded => {
        if (!cancelled) meta = loaded;
      })
      .catch(e => {
        logError(
          `Voice detail failed to load ${memoryId}: ${e instanceof Error ? e.message : String(e)}`,
        );
      });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    const id = attachmentId;
    playbackReady = false;
    if (!id) return;
    let cancelled = false;
    let release = () => {};
    store.media
      .audio(id)
      .then(loaded => {
        release = loaded.release;
        if (cancelled) release();
        else src = loaded.src;
      })
      .catch(e => {
        playbackFailed = true;
        logError(
          store.sealed
            ? "Protected voice audio failed to load"
            : `Voice audio failed to load ${id}: ${e instanceof Error ? e.message : String(e)}`,
        );
      });
    return () => {
      cancelled = true;
      src = undefined;
      release();
    };
  });

  function failPlayback(reason: string) {
    playing = false;
    playbackFailed = true;
    logError(`Voice playback failed for ${memory.id}: ${reason}`);
  }

  async function togglePlayback() {
    const player = audio;
    if (!player) return;
    if (!player.paused) {
      player.pause();
      return;
    }
    try {
      playbackFailed = false;
      await player.play();
    } catch (e) {
      if (player !== audio) return;
      if (
        e instanceof DOMException &&
        e.name === "AbortError" &&
        player.paused
      ) {
        return;
      }
      failPlayback(e instanceof Error ? e.message : String(e));
    }
  }

  function seekTo(fraction: number) {
    if (!audio || totalMs <= 0 || (eagerPlayback && !playbackReady)) return;
    audio.currentTime = (fraction * totalMs) / 1000;
    currentMs = fraction * totalMs;
  }

  function handleTitleInput() {
    persistence?.schedulePatch({ title: title.trim() || undefined });
  }

  async function handleTitleBlur() {
    await persistence?.flushNow();
    if (!store.sealed) await invalidate("memories:list");
  }

  onDestroy(() => audio?.pause());
  const spelling = store.allows("systemSpelling");
</script>

<div class="mx-auto flex w-full max-w-xl flex-col gap-6 pb-24">
  <div
    style="view-transition-name: memory-{memory.id};"
    class="flex flex-col gap-5 rounded-3xl border border-white/5 bg-(--nk-surface) p-5"
  >
    <input
      spellcheck={spelling ? undefined : false}
      {@attach sealedText(!spelling)}
      type="text"
      aria-label="Title"
      bind:value={title}
      oninput={handleTitleInput}
      onblur={handleTitleBlur}
      placeholder={memory.type === "audio" ? "Audio" : "Voice note"}
      class="min-h-11 w-full bg-transparent font-serif text-xl text-white/90 placeholder-white/50 focus:outline-none"
    />

    <VoiceWaveform
      {levels}
      bars={WAVEFORM_BARS}
      {progress}
      onSeek={seekTo}
      label={memory.type === "audio"
        ? "Audio playback position"
        : "Voice note playback position"}
      class="h-20"
    />

    <div class="flex items-center gap-4">
      <button
        type="button"
        onclick={togglePlayback}
        disabled={!peek && (!src || (eagerPlayback && !playbackReady))}
        aria-label={playing ? "Pause" : "Play"}
        class="flex size-12 shrink-0 items-center justify-center rounded-full bg-(--nk-cyan) text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) disabled:opacity-40"
      >
        <Icon icon={playing ? pause : play} class="size-5" />
      </button>
      <span class="text-sm text-white/70 tabular-nums">
        {formatDuration(currentMs)} / {formatDuration(totalMs)}
      </span>
    </div>

    {#if sealed}
      <p class="text-sm text-white/55">
        This plain recording needs repair. Unlock the space containing its
        protected copy once.
      </p>
    {:else if playbackFailed}
      <p class="text-sm text-red-300">This recording could not be played.</p>
    {/if}

    {#if src}
      <audio
        bind:this={audio}
        data-protected-media={store.sealed ? "" : undefined}
        {src}
        preload={eagerPlayback ? "auto" : "metadata"}
        onloadstart={() => (playbackReady = false)}
        oncanplay={() => (playbackReady = true)}
        onplaying={() => (playing = true)}
        onpause={() => (playing = false)}
        onended={() => {
          playing = false;
          currentMs = 0;
        }}
        ontimeupdate={() => (currentMs = (audio?.currentTime ?? 0) * 1000)}
        onloadedmetadata={() => {
          if (audio && Number.isFinite(audio.duration)) {
            measuredMs = audio.duration * 1000;
          }
        }}
        onerror={() => {
          failPlayback(
            `media error code=${audio?.error?.code} message=${audio?.error?.message}`,
          );
        }}
      ></audio>
    {/if}
  </div>

  <div class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4">
    <h3 class="mb-3 text-sm font-medium text-white">Tags</h3>
    <TagManager memoryId={memory.id} {tags} {tagMetas} canEnrich={false} />
  </div>
</div>
