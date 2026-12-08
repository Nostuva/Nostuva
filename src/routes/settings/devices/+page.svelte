<script lang="ts">
  import { onMount } from "svelte";
  import { syncStore } from "$runes";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import Place from "$lib/components/Places/Place.svelte";
  import { devicesPlace } from "./devicesPlace.svelte";
  import DuplicateReview from "./DuplicateReview.svelte";
  import IdentitySetup from "./IdentitySetup.svelte";
  import NetworkSection from "./NetworkSection.svelte";
  import SyncDevices from "./SyncDevices.svelte";
  import SyncSection from "./SyncSection.svelte";

  async function handleSecretsRecovered() {
    await devicesPlace.refreshSecretsStatus();
    await syncStore.start();
  }

  onMount(() => {
    void devicesPlace.load();
  });
</script>

<Place id="devices">
  {#if !devicesPlace.loaded}
    <div class="flex items-center justify-center py-20">
      <div
        class="h-8 w-8 rounded-full border-2 border-(--nk-cyan) border-t-transparent motion-safe:animate-spin"
        role="status"
        aria-label="Loading"
      ></div>
    </div>
  {:else}
    {@const settled = devicesPlace.identityExists && !devicesPlace.joinPending}
    {#if settled}
      <DuplicateReview />
    {/if}
    <div id={SETTING_IDS.sync} class="scroll-mt-24">
      {#if settled}
        <SyncSection
          secretsStatus={devicesPlace.secretsStatus}
          onsecretsrecovered={handleSecretsRecovered}
        />
      {:else}
        <IdentitySetup
          secretsStatus={devicesPlace.secretsStatus}
          oncreated={devicesPlace.identityCreated}
          resumeJoin={devicesPlace.joinPending ? devicesPlace.identity : null}
        />
      {/if}
    </div>

    {#if settled}
      <div id={SETTING_IDS.trustedDevices} class="mt-8 scroll-mt-24">
        <SyncDevices identity={devicesPlace.identity} />
      </div>
    {/if}

    <div class="mt-8">
      <NetworkSection />
    </div>
  {/if}
</Place>
