<script lang="ts">
  import { appStatus, lastBackup, syncStore } from "$runes";
  import { analysisStats } from "$lib/settings/analysisStats.svelte";
  import type { PlaceId } from "$lib/settings/places";

  let { id }: { id: PlaceId } = $props();

  const MAX_TICKS = 5;
  const MAX_DEVICES = 3;

  const analyzed = $derived.by(() => {
    const stats = analysisStats.value;
    return stats && stats.total > 0 ? stats.completed / stats.total : 0;
  });
  const devices = $derived(syncStore.devices.slice(0, MAX_DEVICES));
  const connected = $derived(
    new Set(
      syncStore.status.peerConnections.map(
        connection => connection.deviceIndex,
      ),
    ),
  );
  const ticks = $derived(Math.min(MAX_TICKS, appStatus.trashCount));
</script>

<span class="glance" aria-hidden="true">
  {#if id === "analysis"}
    <i class="meter"><b style:transform="scaleX({analyzed})"></b></i>
  {:else if id === "devices"}
    {#each devices as device (device.deviceIndex)}
      <i
        class="dot"
        class:on={device.isCurrent || connected.has(device.deviceIndex)}
      ></i>
    {/each}
  {:else if id === "trash"}
    {#each Array.from({ length: MAX_TICKS }, (_, index) => index) as tick (tick)}
      <i class="tick" class:on={tick < ticks}></i>
    {/each}
  {:else if id === "backup"}
    <i class="dot" class:on={lastBackup.current !== null}></i>
  {:else}
    <i
      class="dot"
      class:on={appStatus.update !== null}
      class:glow={appStatus.update !== null}
    ></i>
  {/if}
</span>

<style>
  .glance {
    display: flex;
    flex: none;
    align-items: center;
    gap: 3px;
  }

  .meter {
    display: block;
    width: 34px;
    height: 3px;
    overflow: hidden;
    border-radius: 2px;
    background: rgb(255 255 255 / 0.14);
  }

  .meter b {
    display: block;
    height: 100%;
    background: var(--nk-cyan);
    transform-origin: left;
    transition: transform 300ms cubic-bezier(0.2, 0.8, 0.3, 1);
  }

  .dot,
  .tick {
    display: block;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.2);
  }

  .dot {
    width: 6px;
    height: 6px;
  }

  .tick {
    width: 3px;
    height: 10px;
    border-radius: 2px;
  }

  .on {
    background: var(--nk-cyan);
  }

  .tick.on {
    background: rgb(255 255 255 / 0.55);
  }

  .glow {
    box-shadow: 0 0 8px 1px rgb(127 208 240 / 0.5);
  }

  @media (prefers-reduced-motion: reduce) {
    .meter b {
      transition: none;
    }
  }
</style>
