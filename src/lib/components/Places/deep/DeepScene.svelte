<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Attachment } from "svelte/attachments";

  let {
    attach,
    children,
  }: { attach: Attachment<HTMLElement>; children: Snippet } = $props();
</script>

<div class="dscene" {@attach attach}>{@render children()}</div>

<style>
  .dscene {
    position: absolute;
    inset: 0;
    opacity: 0;
    pointer-events: none;
  }

  .dscene :global(em),
  .dscene :global(.name),
  .dscene :global(.note),
  .dscene :global(.core > span),
  .dscene :global(.core > strong),
  .dscene :global(.mark),
  .dscene :global(.line) {
    visibility: hidden;
  }

  .dscene :global(.axis .line),
  .dscene :global(.axis .mark b) {
    visibility: visible;
  }

  .dscene :global(.path) {
    stroke: rgb(191 230 246 / 0.6);
    stroke-width: 1.6;
  }

  .dscene :global(.path.long.dim) {
    stroke: rgb(191 230 246 / 0.2);
  }

  .dscene :global(.halo) {
    border-width: 2px;
  }

  .dscene :global(.halo.on) {
    opacity: 1;
    border-color: rgb(127 208 240 / 0.5);
  }

  .dscene :global(.light .core) {
    box-shadow: 0 0 26px 8px rgb(191 230 246 / 0.65);
  }

  .dscene :global(.wave) {
    border-width: 2.5px;
    border-color: rgb(127 208 240 / 0.95);
  }

  .dscene :global(.wave.weak) {
    border-color: rgb(127 208 240 / 0.4);
  }

  .dscene :global(.edge),
  .dscene :global(.floor) {
    opacity: 1 !important;
  }

  .dscene :global(.edge) {
    border-width: 2px;
    border-color: rgb(127 208 240 / 0.85);
    box-shadow: 0 0 40px 2px rgb(127 208 240 / 0.4);
  }

  .dscene :global(.floor) {
    height: 4px;
    background: rgb(255 255 255 / 0.2);
  }

  .dscene :global(.orb .core) {
    background: transparent;
  }

  .dscene :global(.orb .ring) {
    border-width: 2.5px;
  }

  .dscene :global(.orb .ring.one) {
    border-color: rgb(127 208 240 / 0.85);
  }

  .dscene :global(.pulse) {
    border-width: 2.5px;
    border-color: rgb(191 230 246 / 0.9);
  }
</style>
