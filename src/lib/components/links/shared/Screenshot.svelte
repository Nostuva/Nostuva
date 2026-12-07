<script lang="ts">
  import { useLayer } from "$lib/runes/layers.svelte";
  let {
    src,
    kind,
    label,
    class: className = "",
  }: {
    src: string;
    kind: "phone" | "desktop";
    label: string;
    class?: string;
  } = $props();

  let viewer = $state<HTMLDialogElement>();
  let failed = $state(false);
  let viewerOpen = $state(false);
  useLayer("imageZoom", () => viewerOpen, closeViewer);

  function showViewer() {
    viewer?.showModal();
    viewerOpen = viewer?.open ?? false;
  }

  function closeViewer() {
    viewer?.close();
    viewerOpen = false;
  }
  const width = $derived(kind === "phone" ? 390 : 1440);
  const height = $derived(kind === "phone" ? 844 : 900);
</script>

{#if failed}<p class="p-4 text-sm text-white/70">Screenshot unavailable.</p>
{:else}
  <button
    type="button"
    class={["shot", className]}
    data-kind={kind}
    aria-label="Open the {kind} screenshot of {label}"
    onclick={showViewer}
  >
    <img
      {src}
      {width}
      {height}
      alt=""
      decoding="async"
      onerror={() => {
        closeViewer();
        failed = true;
      }}
    />
  </button>

  <dialog
    bind:this={viewer}
    class="viewer"
    aria-label="{kind} screenshot"
    onclick={event => event.target === viewer && closeViewer()}
    onclose={() => (viewerOpen = false)}
  >
    <div class="scroll">
      <img
        {src}
        alt="Screenshot of {label} at {kind} size"
        onerror={closeViewer}
      />
    </div>
    <button type="button" class="close" onclick={closeViewer}>Close</button>
  </dialog>
{/if}

<style>
  .shot {
    display: block;
    width: 100%;
    padding: 0;
    overflow: hidden;
    cursor: zoom-in;
    background: #101820;
    border: 0;
  }

  .shot img {
    display: block;
    width: 100%;
    height: auto;
  }

  .viewer {
    max-width: min(96vw, 1500px);
    max-height: 94vh;
    padding: 0;
    margin: auto;
    overflow: hidden;
    color: white;
    background: rgb(6 8 12 / 0.96);
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
  }

  .viewer::backdrop {
    background: rgb(0 0 0 / 0.7);
  }

  .scroll {
    max-height: 94vh;
    overflow: auto;
  }

  .scroll img {
    display: block;
    max-width: none;
    margin: 0 auto;
  }

  .close {
    position: absolute;
    top: 10px;
    right: 10px;
    min-height: 44px;
    padding: 0 16px;
    font-size: 0.8125rem;
    color: white;
    background: rgb(0 0 0 / 0.72);
    border: 1px solid var(--nk-hairline);
    border-radius: 999px;
  }
</style>
