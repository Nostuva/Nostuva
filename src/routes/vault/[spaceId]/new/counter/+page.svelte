<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { goto } from "$app/navigation";
  import CounterMaker from "$lib/components/CounterMaker/CounterMaker.svelte";
  import { sessionCreateMemory } from "$lib/commands";
  import { refusePlainWrites } from "$lib/memoryStore/plainWriteGuard";
  import { setMemoryStore } from "$lib/memoryStore";
  import { sealedMakerStore } from "$lib/memoryStore/sealedMaker";
  import { sessionSpaces } from "$runes";
  import type { CreateCounterInput } from "$types";
  import type { PageProps } from "./$types";

  let { data }: PageProps = $props();
  const spaceId = untrack(() => data.spaceId);
  onDestroy(refusePlainWrites());
  setMemoryStore(sealedMakerStore(`/vault/${spaceId}`));
  const authorized = $derived(sessionSpaces.has(spaceId));

  $effect(() => {
    if (authorized) return;
    void tick().then(() => goto("/"));
  });

  async function create(input: CreateCounterInput): Promise<string> {
    const written = await sessionCreateMemory(spaceId, data.epoch, {
      kind: "counter",
      title: input.title,
      counter: {
        kind: input.kind,
        startDate: input.start_date,
        targetDate: input.target_date ?? null,
        timezone: input.timezone ?? null,
        scene: input.scene ?? null,
      },
    });
    const memoryId = written.memoryIds[0];
    if (!memoryId) throw new Error("The counter wasn't sealed");
    return memoryId;
  }
</script>

{#if authorized}
  <CounterMaker {create} hrefFor={id => `/vault/${spaceId}/${id}`} />
{/if}
