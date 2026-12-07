<script lang="ts">
  import Glyph from "./Glyph.svelte";
  import { CAPTURE_STARTS, type CaptureId } from "./types";

  let {
    onStart,
  }: {
    onStart: (id: CaptureId) => void;
  } = $props();
</script>

<ul class="starts" role="menu" aria-label="Add">
  {#each CAPTURE_STARTS as start (start.id)}
    <li>
      <button
        type="button"
        role="menuitem"
        class="start"
        data-capture={start.id}
        onclick={() => onStart(start.id)}
      >
        <Glyph name={start.glyph} size={22} class="text-white/70" />
        {start.label}
      </button>
    </li>
  {/each}
</ul>

<style>
  .starts {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .start {
    display: flex;
    width: 100%;
    height: 84px;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: 16px;
    background: rgb(255 255 255 / 0.03);
    font-size: 13px;
    color: rgb(255 255 255 / 0.82);
    transition:
      background-color 140ms,
      border-color 140ms;
  }

  .start:hover,
  .start:focus-visible {
    border-color: rgb(255 255 255 / 0.22);
    background: rgb(255 255 255 / 0.06);
    outline: none;
  }

  .start:focus-visible {
    outline: 2px solid var(--nk-cyan);
  }
</style>
