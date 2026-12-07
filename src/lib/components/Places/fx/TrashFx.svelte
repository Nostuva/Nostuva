<script lang="ts">
  import type { FieldItem } from "$lib/components/Field/types";
  import { daysLeftText, trashCopy } from "$lib/trash/copy";
  import { SOON_DAYS } from "./poses";
  import { placeSignals } from "./signals.svelte";

  let { item, ringOnly = false }: { item: FieldItem; ringOnly?: boolean } =
    $props();

  const row = $derived(placeSignals.trashRows.find(r => r.id === item.id));
  const lifted = $derived(placeSignals.lifted[item.id]);
  const gone = $derived(placeSignals.gone[item.id]);
  const days = $derived(row?.days ?? lifted?.days ?? gone?.days);
  const asking = $derived(
    placeSignals.trashConfirm === item.id ||
      (placeSignals.trashConfirm === "empty" && !!row) ||
      (ringOnly && !!gone),
  );
  const soon = $derived(days !== undefined && days < SOON_DAYS);
</script>

{#if days !== undefined}
  {#if !ringOnly}
    <p class="days" class:soon class:lifted={!!lifted}>
      {lifted ? trashCopy.toasts.restored(1) : daysLeftText(days)}
    </p>
  {/if}
  <i class="ring" class:strong={ringOnly} class:asking class:lifted={!!lifted}
  ></i>
{/if}

<style>
  .days {
    position: absolute;
    top: 100%;
    left: -10%;
    right: -10%;
    margin: 7px 0 0;
    text-align: center;
    font-size: 12px;
    color: rgb(255 255 255 / 0.62);
    text-shadow: 0 1px 6px rgb(0 0 0 / 0.9);
    transition: color 240ms ease;
  }

  .days.soon {
    color: var(--nk-amber);
  }

  .days.lifted {
    color: var(--nk-cyan);
  }

  .ring {
    position: absolute;
    inset: -3px;
    border-radius: 17px;
    box-shadow: 0 0 0 1.5px rgb(248 113 113 / 0.9);
    opacity: 0;
    transform: scale(1.04);
    transition:
      opacity 200ms ease,
      transform 260ms cubic-bezier(0.2, 0.9, 0.3, 1);
    pointer-events: none;
  }

  .ring.asking {
    opacity: 1;
    transform: scale(1);
  }

  .ring.lifted {
    box-shadow:
      0 0 0 1.5px rgb(127 208 240 / 0.9),
      0 0 28px 4px rgb(127 208 240 / 0.4);
    opacity: 1;
    transform: scale(1.06);
  }

  .ring.strong {
    border-radius: 19px;
    inset: -5px;
  }

  .ring.strong.asking {
    box-shadow:
      0 0 0 5px rgb(248 113 113),
      0 0 36px 10px rgb(248 113 113 / 0.7);
  }

  .ring.strong.lifted {
    box-shadow:
      0 0 0 5px rgb(127 208 240),
      0 0 36px 10px rgb(127 208 240 / 0.7);
  }

  @media (prefers-reduced-motion: reduce) {
    .ring {
      transition: none;
    }
  }
</style>
