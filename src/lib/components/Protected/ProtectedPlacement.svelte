<script lang="ts">
  import { goto } from "$app/navigation";
  import { portal } from "$lib/attachments/portal";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import AddToExistingSpaceSheet from "$lib/components/Spaces/AddToExistingSpaceSheet.svelte";
  import { setSpaceStore } from "$lib/memoryStore/spaceStore";
  import { createVaultSpaceStore } from "$lib/memoryStore/vaultSpace";
  import { getProtectedScope } from "$lib/runes/protectedScope";

  let {
    memoryId,
    beforeMove,
  }: { memoryId: string; beforeMove: () => Promise<unknown> } = $props();
  const scope = getProtectedScope();
  if (scope) setSpaceStore(createVaultSpaceStore(scope.spaceId, scope.epoch));
  let open = $state(false);

  function complete() {
    open = false;
    if (scope) void goto(`/vault/${scope.spaceId}`);
  }
</script>

{#if scope}
  <button
    type="button"
    class="min-h-(--panel-control,36px) w-full rounded-lg px-0.5 text-left text-[0.9375rem] text-white/85 hover:bg-white/6 focus-visible:outline-(--nk-cyan)"
    data-panel-spot="protection"
    onmousedown={event => event.preventDefault()}
    onclick={() => (open = true)}>Move to space</button
  >
  {#if open}
    <div class="contents" use:portal>
      <BottomSheet
        presentation="sheet"
        stacked
        open
        onClose={() => (open = false)}
      >
        <AddToExistingSpaceSheet
          memoryIds={[memoryId]}
          beforePlace={beforeMove}
          onSuccess={complete}
        />
      </BottomSheet>
    </div>
  {/if}
{/if}
