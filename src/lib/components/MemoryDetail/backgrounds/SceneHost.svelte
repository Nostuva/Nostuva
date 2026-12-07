<script lang="ts">
  import { fade } from "svelte/transition";
  import { sceneHost } from "$lib/scene/sceneHost.svelte";
  import { loadGardenStage, loadRoomStage } from "$lib/scene/stageModules";

  const rooms = $derived(sceneHost.room ? [sceneHost.room] : []);
  const gardens = $derived(sceneHost.garden ? [sceneHost.garden] : []);
</script>

{#each rooms as slot (slot.key)}
  <div
    style:--scene-inset-top={slot.insets.top}
    style:--scene-inset-right={slot.insets.right}
    style:--scene-inset-bottom={slot.insets.bottom}
    style:--scene-inset-left={slot.insets.left}
    transition:fade={{ duration: slot.fadeMs }}
  >
    {#await loadRoomStage() then { default: RoomStage }}
      <RoomStage {...slot.props} />
    {/await}
  </div>
{/each}

{#each gardens as slot (slot.key)}
  <div
    style:--scene-inset-top={slot.insets.top}
    style:--scene-inset-right={slot.insets.right}
    style:--scene-inset-bottom={slot.insets.bottom}
    style:--scene-inset-left={slot.insets.left}
    transition:fade={{ duration: slot.fadeMs }}
  >
    {#await loadGardenStage() then { default: GardenStage }}
      <GardenStage {...slot.props} />
    {/await}
  </div>
{/each}
