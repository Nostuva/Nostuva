<script lang="ts">
  import { resampleWaveform } from "$lib/utils/voice";

  let {
    levels,
    bars,
    progress,
    onSeek,
    label = "Waveform",
    class: className = "",
  }: {
    levels: number[];
    bars?: number;
    progress?: number;
    onSeek?: (fraction: number) => void;
    label?: string;
    class?: string;
  } = $props();

  const KEY_STEP = 0.05;

  let element: HTMLDivElement | undefined = $state();
  let scrubbing = false;

  const heights = $derived(bars ? resampleWaveform(levels, bars) : levels);
  const playedBars = $derived(
    progress === undefined ? 0 : Math.round(progress * heights.length),
  );
  // A still waveform (every card) is one string of bars: a screen of voice
  // cards would otherwise be thousands of bars, each with its own effects.
  const stillBars = $derived(
    onSeek || progress !== undefined
      ? ""
      : heights
          .map(
            height =>
              `<i style="height:${Math.max(6, Math.min(100, height))}%"></i>`,
          )
          .join(""),
  );

  function fractionAt(clientX: number): number {
    if (!element) return 0;
    const box = element.getBoundingClientRect();
    return Math.min(1, Math.max(0, (clientX - box.left) / box.width));
  }

  function handlePointerDown(event: PointerEvent) {
    if (!onSeek || !element) return;
    scrubbing = true;
    element.setPointerCapture(event.pointerId);
    onSeek(fractionAt(event.clientX));
  }

  function handlePointerMove(event: PointerEvent) {
    if (scrubbing) onSeek?.(fractionAt(event.clientX));
  }

  function handlePointerUp(event: PointerEvent) {
    scrubbing = false;
    element?.releasePointerCapture(event.pointerId);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (!onSeek || progress === undefined) return;
    if (event.key === "ArrowRight") onSeek(Math.min(1, progress + KEY_STEP));
    else if (event.key === "ArrowLeft")
      onSeek(Math.max(0, progress - KEY_STEP));
    else return;
    event.preventDefault();
  }
</script>

{#snippet columns()}
  {#each heights as height, index (index)}
    <i
      class:pending={progress !== undefined && index >= playedBars}
      style:height="{Math.max(6, Math.min(100, height))}%"
    ></i>
  {/each}
{/snippet}

{#if onSeek}
  <div
    bind:this={element}
    class={["wave seekable", className]}
    role="slider"
    aria-label={label}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round((progress ?? 0) * 100)}
    tabindex="0"
    onpointerdown={handlePointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerUp}
    onpointercancel={handlePointerUp}
    onkeydown={handleKeydown}
  >
    {@render columns()}
  </div>
{:else}
  <div class={["wave", className]} role="img" aria-label={label}>
    {#if stillBars}
      <!-- Numbers only: the heights are computed above. -->
      {@html stillBars}
    {:else}
      {@render columns()}
    {/if}
  </div>
{/if}

<style>
  .wave {
    display: flex;
    gap: clamp(1px, 0.35cqw, 3px);
    align-items: center;
    min-width: 0;
    height: 2rem;
    overflow: hidden;
    container-type: inline-size;
  }

  .seekable {
    min-height: 2.75rem;
    cursor: pointer;
    touch-action: none;
  }

  .seekable:focus-visible {
    outline: 2px solid rgb(255 255 255 / 0.25);
    outline-offset: 4px;
    border-radius: 4px;
  }

  .wave :global(i) {
    flex: 1;
    min-width: 1px;
    border-radius: 2px;
    background: var(--nk-amber);
    opacity: 0.9;
  }

  .wave :global(i.pending) {
    opacity: 0.32;
  }
</style>
