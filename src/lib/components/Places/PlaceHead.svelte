<script lang="ts">
  import { placeById, type PlaceId } from "$lib/settings/places";
  import SettingsLink from "./SettingsLink.svelte";

  interface Props {
    id: PlaceId;
    blurb?: string;
    blurbId?: string;
  }

  let { id, blurb, blurbId }: Props = $props();

  const place = $derived(placeById(id));
</script>

<header class="place-head mb-6">
  <SettingsLink class="mb-3 lg:hidden" />
  <h1 class="nk-title text-[1.75rem]">{place.label}</h1>
  <p id={blurbId} class="nk-body mt-1.5 scroll-mt-24">
    {blurb ?? place.description}
  </p>
</header>
