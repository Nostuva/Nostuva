<script lang="ts">
  import { spaceGlyph, type SpaceLike } from "$lib/utils/spaces";

  let { space, size = 14 }: { space: SpaceLike; size?: number } = $props();
</script>

<span class="space-glyph" aria-hidden="true" style:font-size="{size}px"
  >{spaceGlyph(space)}</span
>

<style>
  .space-glyph {
    display: inline-grid;
    flex: none;
    place-items: center;
    min-width: 1.15em;
    line-height: 1;
    font-weight: 500;
    color: rgb(255 255 255 / 0.85);
  }
</style>
