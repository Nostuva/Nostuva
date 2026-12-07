<script lang="ts">
  import type { CounterDetailProps } from "$types";
  import CounterAutomaticIncreaseView from "./counter/CounterAutomaticIncreaseView.svelte";
  import CounterManualIncreaseView from "./counter/CounterManualIncreaseView.svelte";
  import CounterDecreaseView from "./counter/CounterDecreaseView.svelte";

  let {
    memory,
    counterMeta,
    counterEntries,
    persistence,
    peek = false,
    dock,
  }: CounterDetailProps & { peek?: boolean } = $props();

  function registerFlush(flush: () => void) {
    return persistence?.addFlushSource(flush) ?? (() => {});
  }

  function saveNote(note: string | null) {
    persistence?.schedulePatch({ body: note ?? "" });
  }
</script>

<div class="counter-detail flex min-h-0 w-full flex-1 flex-col">
  {#if counterMeta.kind === "increase_auto"}
    <CounterAutomaticIncreaseView
      memoryTitle={memory.title}
      {counterMeta}
      note={memory.body}
      onnote={saveNote}
      {registerFlush}
      portal={!peek}
      {dock}
    />
  {:else if counterMeta.kind === "increase_manual"}
    <CounterManualIncreaseView
      memoryId={memory.id}
      memoryTitle={memory.title}
      {counterMeta}
      {counterEntries}
      still={peek}
    />
  {:else}
    <CounterDecreaseView
      memoryTitle={memory.title}
      {counterMeta}
      note={memory.body}
      onnote={saveNote}
      {registerFlush}
      portal={!peek}
      {dock}
    />
  {/if}
</div>
