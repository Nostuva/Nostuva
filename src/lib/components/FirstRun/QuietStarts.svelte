<script lang="ts">
  import Glyph from "$lib/components/Shell/Glyph.svelte";
  import { captureHost } from "$lib/components/Shell/captureState.svelte";
  import type { GlyphName } from "$lib/components/Shell/glyphs";
  import type { CaptureId } from "$lib/components/Shell/types";

  interface Start {
    id: CaptureId;
    label: string;
    glyph: GlyphName;
  }

  const STARTS: readonly Start[] = [
    { id: "photo", label: "Photo", glyph: "camera" },
    { id: "file", label: "File", glyph: "file" },
    { id: "voice", label: "Voice", glyph: "mic" },
    { id: "counter", label: "Countdown", glyph: "counter" },
  ];
</script>

<ul class="starts" aria-label="Other ways to start">
  {#each STARTS as start (start.id)}
    <li>
      <button
        type="button"
        class="start"
        data-first-run-start={start.id}
        onclick={() => captureHost.start(start.id)}
      >
        <Glyph name={start.glyph} size={18} />
        {start.label}
      </button>
    </li>
  {/each}
</ul>

<style>
  .starts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 0.25rem 0.5rem;
  }

  .start {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
    border-radius: 999px;
    padding: 0 0.875rem;
    color: rgb(255 255 255 / 0.62);
    font-size: 0.8125rem;
    letter-spacing: 0.02em;
    transition:
      color 200ms,
      background-color 200ms;
  }

  .start:hover {
    background-color: rgb(255 255 255 / 0.05);
    color: rgb(255 255 255 / 0.9);
  }

  .start:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
    color: rgb(255 255 255 / 0.9);
  }

  @media (max-width: 480px) {
    .starts {
      gap: 0.25rem 0;
    }

    .start {
      gap: 0.375rem;
      padding: 0 0.5rem;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .start {
      transition: none;
    }
  }
</style>
