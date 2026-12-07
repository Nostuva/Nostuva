<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PlaceId } from "$lib/settings/places";
  import PlaceHead from "./PlaceHead.svelte";

  interface Props {
    id: PlaceId;
    blurb?: string;
    blurbId?: string;
    children: Snippet;
  }

  let { id, blurb, blurbId, children }: Props = $props();
</script>

<div class="place" data-place-id={id}>
  <PlaceHead {id} {blurb} {blurbId} />
  <div class="place-body">{@render children()}</div>
</div>

<style>
  @media (min-width: 1024px) and (prefers-reduced-motion: no-preference) {
    .place {
      animation: place-in 140ms ease-out;
    }
  }

  @keyframes place-in {
    from {
      opacity: 0.4;
    }
  }
</style>
