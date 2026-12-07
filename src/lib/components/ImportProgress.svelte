<script lang="ts">
  import type { ActivityWork } from "$lib/activity/model";

  let { work }: { work: ActivityWork } = $props();
  const percent = $derived(
    work.progress === null ? undefined : Math.round(work.progress * 100),
  );
</script>

<div
  class="import-progress pointer-events-none w-72 max-w-full rounded-(--nk-radius-inner) border border-(--nk-hairline) px-4 py-3 text-sm text-white/90"
  role="progressbar"
  aria-label={work.label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={percent}
  aria-live="off"
>
  <div class="flex items-center justify-between gap-3">
    <span>{work.label}</span>
    {#if percent !== undefined}
      <span class="shrink-0 text-xs text-white/65 tabular-nums">{percent}%</span
      >
    {/if}
  </div>
  <div
    class="mt-2 h-0.5 overflow-hidden rounded-full bg-white/12"
    aria-hidden="true"
  >
    <div
      class="h-full bg-(--nk-cyan)"
      style:width={percent === undefined ? "25%" : `${percent}%`}
    ></div>
  </div>
</div>

<style>
  .import-progress {
    background:
      linear-gradient(var(--nk-surface), var(--nk-surface)), var(--nk-base);
    box-shadow: 0 14px 32px -12px rgb(0 0 0 / 0.85);
  }
</style>
