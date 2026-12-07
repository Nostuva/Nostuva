<script lang="ts">
  import { fade, fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import Icon from "$lib/components/Icon.svelte";
  import { close, microphone, pause, stop } from "$lib/assets/icons";
  import {
    voiceRecorder,
    WAVEFORM_CAPACITY,
  } from "$lib/runes/voiceRecorder.svelte";
  import { formatDuration } from "$lib/utils/voice";
  import { useLayer } from "$lib/runes/layers.svelte";

  const FLOOR = 5;

  const live = $derived(
    voiceRecorder.phase === "recording" || voiceRecorder.phase === "paused",
  );
  const paused = $derived(voiceRecorder.phase === "paused");
  const bars = $derived.by(() => {
    const heights = voiceRecorder.levels.map(level =>
      Math.max(FLOOR, Math.round(Math.sqrt(level) * 100)),
    );
    const padding = Array<number>(WAVEFORM_CAPACITY - heights.length).fill(0);
    return [...padding, ...heights];
  });
  const statusText = $derived(
    voiceRecorder.phase === "starting"
      ? "Starting microphone…"
      : voiceRecorder.phase === "saving"
        ? "Saving…"
        : paused
          ? "Paused"
          : "Recording",
  );

  useLayer(
    "modal",
    () => voiceRecorder.open,
    () => {
      if (voiceRecorder.confirmingDiscard) voiceRecorder.keepRecording();
      else voiceRecorder.requestCancel();
    },
  );
</script>

{#if voiceRecorder.open}
  <div class="backdrop" transition:fade={{ duration: 160 }} role="presentation">
    <div
      class="recorder"
      role="dialog"
      aria-modal="true"
      aria-label="Voice recorder"
      in:fly={{ y: 24, duration: 260, easing: cubicOut }}
      out:fade={{ duration: 120 }}
    >
      <div class="status" class:paused>
        <span class="dot" aria-hidden="true"></span>
        <span role="status">{statusText}</span>
      </div>

      <p class="elapsed" aria-label="Elapsed time">
        {formatDuration(voiceRecorder.elapsedMs)}
      </p>

      <div class="wave" aria-hidden="true" class:paused>
        {#each bars as height, index (index)}
          <i style:height="{height}%" class:empty={height === 0}></i>
        {/each}
      </div>

      <div class="controls">
        <button
          type="button"
          class="control"
          onclick={() => voiceRecorder.requestCancel()}
          disabled={!live}
        >
          <span class="disc"><Icon icon={close} class="size-5" /></span>
          <span class="caption">Cancel</span>
        </button>

        <button
          type="button"
          class="control"
          onclick={() => voiceRecorder.togglePause()}
          disabled={!live}
        >
          <span class="disc">
            <Icon icon={paused ? microphone : pause} class="size-6" />
          </span>
          <span class="caption">{paused ? "Resume" : "Pause"}</span>
        </button>

        <button
          type="button"
          class="control"
          onclick={() => voiceRecorder.stop()}
          disabled={!live}
        >
          <span class="disc primary"><Icon icon={stop} class="size-6" /></span>
          <span class="caption">Stop</span>
        </button>
      </div>

      {#if voiceRecorder.confirmingDiscard}
        <div class="confirm" role="alertdialog" aria-label="Discard recording">
          <p>Discard this recording?</p>
          <div class="confirm-actions">
            <button type="button" onclick={() => voiceRecorder.keepRecording()}>
              Keep recording
            </button>
            <button
              type="button"
              class="danger"
              onclick={() => voiceRecorder.confirmDiscard()}
            >
              Discard
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgb(0 0 0 / 0.62);
    backdrop-filter: blur(6px);
  }

  .recorder {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: min(32rem, calc(100vw - 2rem));
    padding: 2.25rem 2rem 2rem;
    border: 1px solid rgb(255 255 255 / 0.08);
    border-radius: 1.5rem;
    background: var(--nk-surface-raised);
  }

  @media (max-width: 639px) {
    .backdrop {
      background: var(--nk-base);
      backdrop-filter: none;
    }

    .recorder {
      width: 100%;
      height: 100%;
      padding: calc(env(safe-area-inset-top, 0px) + 1.5rem) 1.5rem
        calc(env(safe-area-inset-bottom, 0px) + 2rem);
      border: 0;
      border-radius: 0;
      background: transparent;
      gap: 2rem;
    }
  }

  .status {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    color: rgb(255 255 255 / 0.7);
    font-size: 0.8125rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 9999px;
    background: #f87171;
    animation: pulse 1.4s ease-in-out infinite;
  }

  .status.paused .dot {
    background: var(--nk-amber);
    animation: none;
  }

  .elapsed {
    margin: 0;
    color: rgb(255 255 255 / 0.92);
    font-size: 3.5rem;
    font-variant-numeric: tabular-nums;
    font-weight: 300;
    letter-spacing: 0.02em;
    line-height: 1;
  }

  .wave {
    display: flex;
    gap: 2px;
    align-items: center;
    width: 100%;
    height: 6rem;
    overflow: hidden;
  }

  @media (max-width: 639px) {
    .wave {
      height: 9rem;
    }
  }

  .wave i {
    flex: 1;
    min-width: 1px;
    border-radius: 2px;
    background: var(--nk-amber);
    transition: height 60ms linear;
  }

  .wave i.empty {
    background: rgb(255 255 255 / 0.08);
    height: 4% !important;
  }

  .wave.paused i {
    opacity: 0.4;
  }

  .controls {
    display: flex;
    gap: 2rem;
    align-items: flex-start;
    justify-content: center;
  }

  .control {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    align-items: center;
    color: rgb(255 255 255 / 0.75);
  }

  .control:disabled {
    opacity: 0.4;
  }

  .control:focus-visible .disc {
    outline: 2px solid rgb(255 255 255 / 0.5);
    outline-offset: 2px;
  }

  .disc {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 3.5rem;
    height: 3.5rem;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.09);
    transition: background 150ms;
  }

  .control:not(:disabled):hover .disc {
    background: rgb(255 255 255 / 0.16);
  }

  .disc.primary {
    width: 4.25rem;
    height: 4.25rem;
    background: var(--nk-cyan);
    color: var(--nk-base);
  }

  .control:not(:disabled):hover .disc.primary {
    background: var(--nk-cyan-soft);
  }

  .caption {
    font-size: 0.75rem;
    letter-spacing: 0.04em;
  }

  .confirm {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    align-items: center;
    justify-content: center;
    border-radius: inherit;
    background: var(--nk-surface-sheet);
  }

  .confirm p {
    margin: 0;
    color: rgb(255 255 255 / 0.9);
    font-size: 1.125rem;
  }

  .confirm-actions {
    display: flex;
    gap: 0.75rem;
  }

  .confirm-actions button {
    padding: 0.625rem 1.125rem;
    border-radius: 0.75rem;
    background: rgb(255 255 255 / 0.1);
    color: rgb(255 255 255 / 0.9);
    font-size: 0.875rem;
  }

  .confirm-actions .danger {
    background: #b91c1c;
    color: white;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dot {
      animation: none;
    }
  }
</style>
