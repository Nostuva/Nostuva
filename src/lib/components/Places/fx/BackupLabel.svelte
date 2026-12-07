<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import { backupProgress } from "$lib/runes/backupProgress.svelte";
  import { percentOf, stageLabel } from "$lib/utils/backupProgress";
  import type { BackupMode } from "./poses";

  let { rect, mode }: { rect: Rect; mode: BackupMode } = $props();

  const LABELS: Record<BackupMode, string> = {
    idle: "",
    export: "Preparing backup…",
    exported: "Backup exported",
    verify: "Verifying backup…",
    unfold: "Backup checked and ready",
  };

  const w = $derived(Math.min(rect.w * 0.5, 260));
  const cx = $derived(rect.x + rect.w / 2);
  const cy = $derived(rect.y + rect.h / 2);
  let label = $state("");

  const exportLabel = $derived.by(() => {
    const progress = backupProgress.current;
    if (!progress) return LABELS.export;
    const percent = percentOf(progress);
    const name = stageLabel(progress.stage);
    return percent === null ? `${name}…` : `${name} · ${percent}%`;
  });

  $effect(() => {
    if (mode === "export") label = exportLabel;
    else if (LABELS[mode]) label = LABELS[mode];
  });
</script>

<p
  class="state"
  class:on={!!LABELS[mode]}
  style="left:{cx}px;top:{cy + w * 0.62 + 18}px"
>
  {label}
</p>

<style>
  .state {
    position: absolute;
    margin: 0;
    padding: 4px 12px;
    border-radius: 999px;
    font-size: 12.5px;
    color: rgb(255 255 255 / 0.9);
    background: rgb(11 15 22 / 0.86);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
    white-space: nowrap;
    translate: -50% 0;
    opacity: 0;
    transform: translateY(6px);
    transition:
      opacity 240ms ease,
      transform 300ms cubic-bezier(0.2, 0.8, 0.3, 1);
  }

  .state.on {
    opacity: 1;
    transform: none;
  }
</style>
