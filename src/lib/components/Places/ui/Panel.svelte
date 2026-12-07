<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    children: Snippet;
  }

  let { children, ...rest }: Props = $props();
</script>

<div
  class="place-box rounded-(--nk-radius-card) bg-white/[0.035] p-4 ring-1 ring-white/6"
  {...rest}
>
  {@render children()}
</div>
