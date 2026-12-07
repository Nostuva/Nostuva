<script lang="ts">
  interface Props {
    checked: boolean;
    disabled?: boolean;
    busy?: boolean;
    labelledby: string;
    describedby?: string;
    compact?: boolean;
    onchange: () => void;
  }

  let {
    checked,
    disabled = false,
    busy = false,
    labelledby,
    describedby,
    compact = false,
    onchange,
  }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-labelledby={labelledby}
  aria-describedby={describedby}
  aria-busy={busy}
  {disabled}
  onclick={onchange}
  class={[
    "relative shrink-0 rounded-full transition-colors before:absolute before:-inset-2 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:cursor-not-allowed disabled:opacity-50",
    compact ? "h-[22px] w-10 before:-inset-y-[11px]" : "h-7 w-12",
    checked ? "bg-(--nk-cyan)" : compact ? "bg-(--nk-paper)/30" : "bg-white/10",
  ]}
>
  <span
    class={[
      "absolute rounded-full shadow transition-transform",
      compact ? "top-[3px] left-[3px] size-4" : "top-0.5 left-0.5 size-6",
      checked
        ? compact
          ? "translate-x-[18px] bg-zinc-950"
          : "translate-x-5 bg-zinc-950"
        : "bg-white",
    ]}
  ></span>
</button>
