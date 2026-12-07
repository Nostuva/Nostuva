<script lang="ts">
  import Icon from "../Icon.svelte";
  import { clockRepeat } from "$icons";
  import { taskSelection } from "$runes";
  import { memoryStore } from "$lib/memoryStore";

  interface Props {
    memoryId: string;
  }

  let { memoryId }: Props = $props();

  const count = $derived(taskSelection.selectedIds.size);
  const reminders = memoryStore().allows("reminders");
</script>

<div data-note-task-selection class="flex min-h-11 items-center gap-3 text-sm">
  <span class="text-teal-300">{count} selected</span>
  <span class="text-white/40" aria-hidden="true">·</span>
  {#if reminders}
    <button
      type="button"
      class="flex min-h-11 items-center gap-1.5 rounded-md text-(--nk-amber) transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
      onclick={() => taskSelection.openConfig(memoryId, "tasks")}
      disabled={count === 0}
    >
      <Icon icon={clockRepeat} class="size-4.5" />
      <span class="text-white/90">Repeat</span>
    </button>
  {/if}
  <button
    type="button"
    class="ml-auto min-h-11 rounded-md px-1 text-white/62 transition-colors hover:text-white/90 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
    onclick={() => taskSelection.clear()}
  >
    Clear
  </button>
</div>
