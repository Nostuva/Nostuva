<script lang="ts">
  import { menuGlyphs, type MenuGlyphName } from "./menuGlyphs";

  interface Props {
    name: MenuGlyphName;
    size?: number;
  }

  let { name, size = 18 }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {@html menuGlyphs[name]}
</svg>

<style>
  svg {
    display: block;
    flex: none;
    pointer-events: none;
  }

  svg :global(.solid) {
    fill: currentColor;
    stroke: none;
  }
</style>
