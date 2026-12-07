<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  interface Props extends HTMLAttributes<HTMLDivElement> {
    tone?: "info" | "error";
    children: Snippet;
  }

  let { tone = "info", children, ...rest }: Props = $props();
</script>

<div
  class={[
    "place-box rounded-(--nk-radius-inner) px-3 py-2.5 text-[0.8125rem] leading-snug",
    tone === "error"
      ? "bg-red-500/8 text-red-300 ring-1 ring-red-500/20"
      : "bg-white/5 text-white/70 ring-1 ring-white/8",
  ]}
  {...rest}
>
  {@render children()}
</div>
