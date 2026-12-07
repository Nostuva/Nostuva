<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { settings } from "$icons";

  interface Props {
    modeLabel: string;
    dateLabel: string;
    onOpenConfig: () => void;
  }

  let { modeLabel, dateLabel, onOpenConfig }: Props = $props();
</script>

<nav
  class="counter-toolbar safe-area-pb flex items-center gap-2 border-t border-white/6 bg-zinc-950/95 px-4 py-3 backdrop-blur-sm"
  aria-label="Counter actions"
>
  <div class="min-w-0 flex-1">
    <p class="truncate text-sm font-medium text-white/90">{modeLabel}</p>
    <p class="truncate text-xs text-white/50">{dateLabel}</p>
  </div>

  <div class="flex items-center gap-1">
    <button
      type="button"
      class="toolbar-btn-info flex h-10 w-10 items-center justify-center rounded-full border border-(--nk-amber)/30 bg-(--nk-amber)/10 text-(--nk-amber) transition-colors hover:bg-(--nk-amber)/18"
      onclick={onOpenConfig}
      aria-label="Counter settings"
    >
      <Icon icon={settings} class="h-5 w-5" />
    </button>
  </div>
</nav>

<style>
  .safe-area-pb {
    padding-bottom: max(0.75rem, var(--app-safe-area-bottom));
  }
</style>
