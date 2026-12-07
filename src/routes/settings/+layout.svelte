<script lang="ts">
  import { onDestroy, onMount, type Snippet } from "svelte";
  import { afterNavigate, beforeNavigate } from "$app/navigation";
  import { page } from "$app/state";
  import { syncStore } from "$runes";
  import { isPlaceUrl, useLeaveGuard } from "$lib/components/Field";
  import { leaveLibraryExit } from "$lib/components/Places/libraryReturn";
  import {
    noteSettingsNavigation,
    replaceSettingsEntry,
  } from "$lib/components/Places/indexReturn";
  import { resetSignals } from "$lib/components/Places/fx/signals.svelte";
  import PlacesFrame from "$lib/components/Places/PlacesFrame.svelte";
  import { analysisStats } from "$lib/settings/analysisStats.svelte";
  import { jumpToSetting } from "$lib/settings/jump";
  import { PLACES, SETTINGS_INDEX } from "$lib/settings/places";
  import { movedSettingHref, settingAnchor } from "$lib/settings/catalog";
  import { loadSettings } from "$lib/settings/registry";
  import { devicesPlace } from "./devices/devicesPlace.svelte";

  const LIBRARY = "/";
  const SIDE_BY_SIDE = "(min-width: 1024px)";

  useLeaveGuard(
    url =>
      isPlaceUrl(url) ||
      url.pathname !== LIBRARY ||
      !matchMedia(SIDE_BY_SIDE).matches,
  );

  let { children }: { children: Snippet } = $props();

  const place = $derived(
    PLACES.find(candidate => page.url.pathname.startsWith(candidate.href))
      ?.id ?? null,
  );

  function inSettings(url: URL | undefined): boolean {
    return url?.pathname.startsWith(SETTINGS_INDEX) ?? false;
  }

  beforeNavigate(({ to, type }) => {
    if (to && !inSettings(to.url)) leaveLibraryExit(type, to.url);
  });

  afterNavigate(({ from, to, type }) => {
    noteSettingsNavigation(from?.url, to?.url, type);
  });

  let stopJump = () => {};

  onMount(() => {
    void loadSettings();
    void devicesPlace.load();
    let destroyed = false;
    const detachers: (() => void)[] = [];
    for (const attach of [
      () => syncStore.attach(),
      () => analysisStats.attach(),
    ]) {
      void attach().then(detach => {
        if (destroyed) detach();
        else detachers.push(detach);
      });
    }
    return () => {
      resetSignals();
      destroyed = true;
      detachers.forEach(detach => detach());
    };
  });

  afterNavigate(({ to }) => {
    stopJump();
    stopJump = () => {};
    const moved = to && movedSettingHref(to.url);
    if (moved) {
      void replaceSettingsEntry(moved);
      return;
    }
    const anchor = to ? settingAnchor(to.url) : "";
    if (anchor) stopJump = jumpToSetting(anchor);
  });

  onDestroy(() => stopJump());
</script>

<PlacesFrame {place}>
  {@render children()}
</PlacesFrame>

<style>
  :global([data-setting-highlight]) {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
    border-radius: var(--nk-radius-inner);
  }
</style>
