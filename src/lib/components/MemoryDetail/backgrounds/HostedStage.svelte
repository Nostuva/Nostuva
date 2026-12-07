<script lang="ts" generics="K extends HostedKind">
  import { untrack } from "svelte";
  import {
    claimScene,
    type HostedKind,
    type SceneClaim,
  } from "$lib/scene/sceneHost.svelte";

  let { kind, ...claim }: { kind: K } & SceneClaim<K> = $props();

  claimScene(
    untrack(() => kind),
    () => ({ ...claim }),
  );
</script>
