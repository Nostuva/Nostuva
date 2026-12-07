<script lang="ts">
  import { untrack } from "svelte";
  import { afterNavigate } from "$app/navigation";
  import { page } from "$app/state";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import Palette from "./Palette.svelte";
  import { palette } from "./paletteState.svelte";
  import { isSearchShortcut, shortcutOwner } from "./shortcut";

  const compact = $derived(formFactor.compact);
  const shellMounted = $derived(palette.host !== null);
  const insideVault = $derived(page.url.pathname.startsWith("/vault/"));

  $effect(() => {
    if (shellMounted || insideVault) untrack(() => palette.discardOverlay());
  });

  $effect(() => {
    if (palette.host && palette.pendingLibraryAction)
      palette.resumeLibraryAction();
  });

  afterNavigate(navigation => {
    if (navigation.to?.url.pathname !== "/")
      palette.pendingLibraryAction = null;
  });

  function onKeydown(event: KeyboardEvent) {
    if (insideVault) return;
    if (!isSearchShortcut(event, getOsType())) return;
    if (shortcutOwner(shellMounted) !== "overlay") return;
    event.preventDefault();
    palette.togglePalette();
  }
</script>

<svelte:window onkeydowncapture={onKeydown} />

{#if !shellMounted && !insideVault}
  <Palette phone={compact} own />
{/if}
