<script lang="ts">
  import { GLYPHS, type GlyphName } from "./glyphs";

  let {
    name,
    size = 20,
    class: className = "",
  }: { name: GlyphName; size?: number; class?: string } = $props();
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
  class={["pointer-events-none shrink-0", className]}
  aria-hidden="true"
>
  <path d={GLYPHS[name]} />
</svg>
