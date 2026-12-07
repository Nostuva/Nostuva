<script lang="ts">
  let {
    condensed,
    drag = false,
    space = false,
  }: { condensed: boolean; drag?: boolean; space?: boolean } = $props();
</script>

<div
  class="ground"
  data-condensed={condensed}
  data-space={space}
  data-tauri-drag-region={drag ? "" : undefined}
></div>

<style>
  .ground {
    position: absolute;
    inset: 0;
    background: transparent;
    transition: background-color 160ms ease;
  }

  .ground[data-condensed="true"] {
    background: #07090d;
    box-shadow: 0 1px 0 var(--nk-hairline);
  }

  .ground[data-condensed="true"][data-space="true"] {
    background: #09090b;
  }

  @media (prefers-reduced-motion: reduce) {
    .ground {
      transition-duration: 1ms;
    }
  }
</style>
