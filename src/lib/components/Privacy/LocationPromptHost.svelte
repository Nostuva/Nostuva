<script lang="ts">
  import { useLayer } from "$lib/runes/layers.svelte";
  import { locationPrompt } from "$lib/privacy/locationPrompt.svelte";
  import LocationPromptDialog from "./LocationPromptDialog.svelte";

  const pending = $derived(locationPrompt.pending);

  useLayer(
    "modal",
    () => pending !== null,
    () => locationPrompt.dismiss(),
  );
</script>

{#if pending}
  <LocationPromptDialog count={pending.count} />
{/if}
