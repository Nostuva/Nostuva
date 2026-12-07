<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  interface Props extends HTMLInputAttributes {
    value?: string;
    ref?: HTMLInputElement;
    label: string;
    mono?: boolean;
  }

  let {
    value = $bindable(""),
    ref = $bindable(),
    label,
    mono = false,
    class: className = "",
    ...rest
  }: Props = $props();
</script>

<input
  aria-label={label}
  bind:this={ref}
  bind:value
  class={[
    "min-h-11 w-full rounded-(--nk-radius-inner) border border-white/10 bg-white/5 px-3 text-[0.875rem] text-white/90 transition-colors outline-none placeholder:text-white/50 focus:border-(--nk-cyan) pointer-coarse:min-h-11",
    mono && "font-mono text-[0.8125rem]",
    className,
  ]}
  {...rest}
/>
