<script lang="ts">
  import { onMount } from "svelte";
  import { TemporalMemory } from "$components";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { rectOf } from "./flight";
  import QuietStarts from "./QuietStarts.svelte";
  import { rememberStageRect } from "./stageOrigin";

  let {
    centered = true,
    target = null,
  }: { centered?: boolean; target?: HTMLElement | null } = $props();
  let column: HTMLDivElement | undefined = $state();

  const compact = $derived(formFactor.compact);

  function composerOf(root: HTMLElement) {
    return root.querySelector<HTMLElement>("[data-composer]");
  }

  onMount(() => {
    const root = column;
    if (!root) return;
    const remember = () => {
      if (!centered) return;
      const panel = composerOf(root);
      if (panel) rememberStageRect(rectOf(panel));
    };
    const observer = new ResizeObserver(remember);
    observer.observe(root);
    window.addEventListener("resize", remember);
    remember();
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", remember);
    };
  });
</script>

<div class:first-run-stage={centered} class:compact hidden={!centered}>
  <div
    class="column"
    bind:this={column}
    data-ghost-clear={centered ? "" : undefined}
  >
    <TemporalMemory {centered} target={centered ? null : target} />
    {#if centered}
      <QuietStarts />
      {#if !compact}
        <p class="drop-hint">Or drop a file anywhere in this window.</p>
      {/if}
    {/if}
  </div>
</div>

<style>
  .first-run-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: calc(100dvh - 60px - 2rem);
    padding-bottom: 6dvh;
  }

  .first-run-stage.compact {
    min-height: calc(
      100dvh - var(--app-safe-area-top) - var(--app-top-gap) -
        var(--app-safe-area-bottom) - 88px - 1.5rem
    );
  }

  .column {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 1rem;
    width: clamp(min(38rem, 100%), 50vw, 60rem);
  }

  .drop-hint {
    text-align: center;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    letter-spacing: 0.04em;
  }
</style>
