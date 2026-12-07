<script lang="ts">
  import type { FieldItem } from "$lib/components/Field/types";
  import { conflictPair, MINE_ID, THEIRS_ID } from "./conflictPair.svelte";

  let { item }: { item: FieldItem } = $props();

  const side = $derived(
    item.id === MINE_ID
      ? conflictPair.view?.mine
      : item.id === THEIRS_ID
        ? conflictPair.view?.theirs
        : null,
  );
</script>

{#if side}
  <p class="who">{side.device}</p>
{/if}

<style>
  .who {
    position: absolute;
    top: 100%;
    left: 0;
    right: 0;
    margin: 8px 0 0;
    text-align: center;
    font-size: 12px;
    color: rgb(255 255 255 / 0.62);
  }
</style>
