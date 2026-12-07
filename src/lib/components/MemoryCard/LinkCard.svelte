<script lang="ts">
  import { untrack } from "svelte";
  import type { CardProps } from "./registry";
  import LinkPlate from "../links/LinkPlate.svelte";
  import { debug } from "@tauri-apps/plugin-log";
  import { linkRevision } from "$lib/links/changes.svelte";
  import { getLinkMemory } from "$lib/commands/links";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import type { LinkMemory } from "$lib/types/links";
  import { linkView } from "$lib/links/view";
  import { platformSupportsCapture } from "$lib/links/captureState";
  import { type as getOsType } from "@tauri-apps/plugin-os";

  let { memory, variant = "compact" }: CardProps = $props();
  const insideProtected = !!getProtectedScope();
  let details = $state<LinkMemory | null>(null);
  const link = $derived(
    linkView(
      memory,
      details?.memoryId === memory.id ? details : null,
      [],
      platformSupportsCapture(getOsType()),
    ),
  );
  const stateKey = $derived(
    `${memory.id}:${memory.updated_at}:${linkRevision(memory.id)}`,
  );
  $effect(() => {
    stateKey;
    if (insideProtected) return;
    const id = untrack(() => memory.id);
    let active = true;
    getLinkMemory(id).then(
      value => {
        if (active) details = value;
      },
      reason => {
        void debug(`Link card state unavailable for ${id}: ${reason}`);
      },
    );
    return () => {
      active = false;
    };
  });
</script>

<LinkPlate {variant} {link} />
