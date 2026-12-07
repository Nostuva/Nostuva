<script lang="ts">
  import { networkStore } from "$runes";
  import type { TransferKind } from "$commands";

  let {
    kind,
    variant = "tint",
  }: {
    kind: TransferKind;
    variant?: "tint" | "solid";
  } = $props();
</script>

<button
  type="button"
  onclick={() => networkStore.useMobileData(kind)}
  class={[
    "shrink-0 font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)",
    variant === "tint" &&
      "rounded-xl border border-(--nk-cyan-soft)/20 bg-(--nk-cyan)/12 px-3 py-2 text-xs text-(--nk-cyan-soft)/85 hover:bg-(--nk-cyan)/18",
    variant === "solid" &&
      "rounded-lg bg-(--nk-cyan) px-4 py-2 text-sm text-zinc-950 hover:bg-(--nk-cyan-soft)",
  ]}
>
  Use mobile data
</button>
