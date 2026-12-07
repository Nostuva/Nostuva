<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { traceMode } from "./traceMode.svelte";

  onMount(() => {
    void traceMode.refresh();
    const unlisten = listen(
      "diagnostics:trace",
      () => void traceMode.refresh(),
    ).catch(() => () => {});
    return () => {
      void unlisten.then(dispose => dispose()).catch(() => {});
    };
  });

  $effect(() => {
    if (!traceMode.active) return;
    const timer = setInterval(() => void traceMode.refresh(), 10_000);
    return () => clearInterval(timer);
  });
</script>

{#if traceMode.active}
  <div
    class="fixed right-3 bottom-[calc(env(safe-area-inset-bottom)+5rem)] z-[100] flex items-center gap-3 rounded-xl border border-(--nk-hairline) bg-(--nk-surface) px-4 py-2 text-sm text-(--nk-cyan) shadow-lg"
  >
    <a href="/settings/about#trace-mode" class="underline underline-offset-4"
      ><span role="status"
        >Trace mode · {traceMode.remainingMinutes} min left</span
      ></a
    >
    <button
      type="button"
      class="cursor-pointer"
      disabled={traceMode.saving}
      onclick={() => void traceMode.set(false)}>Stop</button
    >
  </div>
{/if}
