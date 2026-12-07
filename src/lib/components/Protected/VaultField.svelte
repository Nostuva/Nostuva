<script lang="ts">
  import { Field, type Rect } from "$lib/components/Field";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { CARD_FIELD_REST_FPS } from "$lib/spaces/scene";
  import { spaceBackdrop } from "$lib/spaces/backdrops";
  import SpaceScene from "$lib/components/Spaces/SpaceScene.svelte";
  import { sessionSpaces } from "$runes";
  import { vaultFieldMemories } from "$lib/utils/vaultField";
  import type { ProtectedSpaceView } from "$lib/types";

  const FIELD_FILL = 14;
  const PHONE_FIELD_DIM = 0.33;
  const QUIET = "[data-field-quiet]";

  let { space }: { space: ProtectedSpaceView } = $props();

  const compact = $derived(formFactor.compact);
  const open = $derived(sessionSpaces.has(space.id));
  const memories = $derived(vaultFieldMemories(space.memories));
  const backdrop = $derived(spaceBackdrop(space.backdrop));

  function quietZones(): Rect[] {
    return [...document.querySelectorAll(QUIET)].map(element => {
      const box = element.getBoundingClientRect();
      return { x: box.x, y: box.y, w: box.width, h: box.height };
    });
  }
</script>

{#if open}
  <div class="vault-field" aria-hidden="true" data-backdrop={backdrop}>
    {#if backdrop === "field"}
      <Field
        {memories}
        composition="space-depth"
        fill={FIELD_FILL}
        veiled
        restFps={CARD_FIELD_REST_FPS}
        far={compact}
        dim={compact ? PHONE_FIELD_DIM : 0}
        clear={quietZones}
        surge={space.memories.length}
      />
    {:else}
      <!-- A protected Space keeps no saved place: the scene id is a sealed setting. -->
      {#key backdrop}<SpaceScene scene={backdrop} remember={false} />{/key}
      <div class="band"></div>
    {/if}
  </div>
{/if}

<style>
  .vault-field {
    position: fixed;
    inset: 0;
    z-index: 0;
    background: #09090b;
    pointer-events: none;
  }

  .band {
    position: absolute;
    inset: 0 0 auto 0;
    height: 190px;
    background: linear-gradient(to bottom, rgb(9 9 11 / 0.72), rgb(9 9 11 / 0));
  }
</style>
