<script lang="ts">
  import { MONTH_GLYPHS } from "./monthGlyphs";

  interface Props {
    month: number;
    filled?: boolean;
    class?: string;
  }

  let { month, filled = false, class: className = "size-9" }: Props = $props();

  const glyph = $derived(MONTH_GLYPHS[month]);
  const maskId = $props.id();
</script>

<svg
  viewBox="0 0 48 48"
  class={className}
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if filled}
    <mask
      id={maskId}
      maskUnits="userSpaceOnUse"
      x="0"
      y="0"
      width="48"
      height="48"
    >
      <rect width="48" height="48" fill="white" stroke="none" />
      {#each glyph.details as path, index (index)}
        <path d={path} stroke="black" />
      {/each}
    </mask>
    <g mask="url(#{maskId})" fill="currentColor">
      {#each glyph.shapes as path, index (index)}
        <path d={path} />
      {/each}
    </g>
  {:else}
    {#each glyph.shapes as path, index (index)}
      <path d={path} />
    {/each}
    {#each glyph.details as path, index (index)}
      <path d={path} />
    {/each}
  {/if}
  {#each glyph.strokes as path, index (index)}
    <path d={path} />
  {/each}
</svg>
