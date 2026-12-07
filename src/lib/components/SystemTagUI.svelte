<script lang="ts">
  import type { TodoMeta } from "$lib/db/todos";
  import { formatDateTime } from "$lib/utils/formatDateTime";

  interface Props {
    memoryId: string;
    tags: string[];
    todoMeta: TodoMeta | null;
  }

  let { tags, todoMeta }: Props = $props();

  const isTodo = $derived(tags.includes("todo"));
</script>

{#if isTodo && todoMeta}
  <div class="rounded-2xl border border-(--nk-cyan)/20 bg-(--nk-cyan)/10 p-4">
    <div class="flex items-center gap-3">
      <div class="flex-1">
        <span
          class="text-xs font-bold tracking-wider text-(--nk-cyan) uppercase"
          >To-do</span
        >
        <span class="block text-sm text-(--nk-cyan-soft)">
          Each checklist item keeps its own state.
        </span>
        {#if todoMeta.last_reset_at}
          <span class="mt-1 block text-xs text-(--nk-cyan-soft)/60">
            Last reset {formatDateTime(todoMeta.last_reset_at, {
              year: "always",
            })}
          </span>
        {/if}
      </div>
    </div>
  </div>
{/if}
