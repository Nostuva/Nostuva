<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Kind = "primary" | "ghost" | "danger" | "quiet";

  interface Props extends HTMLButtonAttributes {
    kind?: Kind;
    href?: string;
    children: Snippet;
  }

  let {
    kind = "ghost",
    href,
    children,
    class: className = "",
    ...rest
  }: Props = $props();

  const looks: Record<Kind, string> = {
    primary: "bg-(--nk-cyan) text-zinc-950 hover:bg-(--nk-cyan-soft)",
    ghost:
      "border border-white/14 text-white/85 hover:border-white/30 hover:text-white",
    danger: "text-red-400 hover:text-red-300",
    quiet: "text-(--nk-cyan) hover:text-(--nk-cyan-soft)",
  };

  const shape =
    "inline-flex min-h-11 cursor-pointer items-center justify-center rounded-(--nk-radius-inner) px-4 text-[0.8125rem] font-medium transition-colors duration-150 pointer-coarse:min-h-11 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:cursor-not-allowed disabled:opacity-50";
</script>

{#if href}
  <a {href} class={[shape, looks[kind], className]}>{@render children()}</a>
{:else}
  <button type="button" class={[shape, looks[kind], className]} {...rest}>
    {@render children()}
  </button>
{/if}
