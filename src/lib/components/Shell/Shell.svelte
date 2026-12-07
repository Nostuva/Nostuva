<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { openPlace } from "../Places/openPlace";
  import { beforeNavigate } from "$app/navigation";
  import { page } from "$app/state";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import type { Space } from "$lib/db";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { getMemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { loadSettings } from "$lib/settings/registry";
  import { palette } from "../Palette/paletteState.svelte";
  import { isSearchShortcut } from "../Palette/shortcut";
  import { SETTINGS_INDEX } from "$lib/settings/places";
  import { isTextEntry } from "$lib/utils/focus";
  import { isPhonePlatform } from "$lib/utils";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { rememberLibraryExit } from "../Places/libraryReturn";
  import { trackChrome } from "./chrome.svelte";
  import { captureHost } from "./captureState.svelte";
  import CapturePanel from "./CapturePanel.svelte";
  import { startNote } from "./compose";
  import DensityNote from "./DensityNote.svelte";
  import { pinchDensity, setDensity, stepDensity } from "./density.svelte";
  import Dock from "./Dock.svelte";
  import LotusPanel from "./LotusPanel.svelte";
  import { LOTUS_METRICS } from "./lotusLayout";
  import Popover from "./Popover.svelte";
  import { search as mainSearch, type SearchModel } from "./search.svelte";
  import {
    closePanel,
    foldDockSearch,
    revealDockSearch,
    shellUi,
  } from "./panelState.svelte";
  import SpaceTiles from "./SpaceTiles.svelte";
  import Stack from "./Stack.svelte";
  import StripGround from "./StripGround.svelte";
  import TitleRow from "./TitleRow.svelte";
  import type { CaptureId, ShellContext } from "./types";

  const WHEEL_STEP_MS = 140;

  let {
    context,
    spaces,
    search = mainSearch,
    capture,
  }: {
    context: ShellContext;
    spaces: Space[];
    search?: SearchModel;
    capture?: (id: CaptureId) => void;
  } = $props();

  const grid = getMemoryGrid();
  const platform = getOsType();
  const phonePlatform = isPhonePlatform(platform);
  const compact = $derived(formFactor.compact);
  const mac = overlayTitlebar;

  let lastWheel = 0;

  const scope = $derived(
    context.kind === "space"
      ? context.space
      : (spaces.find(
          space => space.slug === page.url.searchParams.get("space"),
        ) ?? null),
  );
  const stackClearance = $derived(
    compact
      ? `calc(max(var(--app-safe-area-bottom), ${shellUi.lift}px) + ${shellUi.dockAway ? 8 : 72}px)`
      : "16px",
  );

  $effect(() => {
    const root = document.documentElement.style;
    root.setProperty("--shell-stack-bottom", compact ? stackClearance : "0px");
    return () => root.removeProperty("--shell-stack-bottom");
  });

  $effect(() => {
    if (search.sealed) return;
    palette.host = {
      spaces,
      scope,
      grid,
      startCapture,
      livePush: context.kind === "library",
      members: context.kind === "space" ? context.space.memories : null,
    };
    return () => {
      palette.host = null;
    };
  });

  $effect(() => {
    if (!search.sealed) palette.followMembers();
  });

  let shownCompact = untrack(() => compact);

  $effect.pre(() => {
    if (compact === shownCompact) return;
    shownCompact = compact;
    search.carryFocus();
    closePanel();
    void tick().then(() => search.settleCarry());
  });

  $effect(() => {
    void compact;
    return untrack(trackChrome);
  });

  beforeNavigate(({ from, to }) => {
    if (!search.sealed && from && to) rememberLibraryExit(from.url, to.url);
  });

  onMount(() => {
    if (!search.sealed) void search.loadRecents();
    void loadSettings();
    const stopPinch = phonePlatform ? pinchDensity() : () => {};
    return () => {
      stopPinch();
      closePanel();
      search.clearPassword();
      foldDockSearch();
      search.closePower();
      if (search.commands) search.text = "";
    };
  });

  function typing(target: EventTarget | null): boolean {
    return target instanceof Element && isTextEntry(target);
  }

  function onKeydown(event: KeyboardEvent) {
    const mod = event.metaKey || event.ctrlKey;
    if (mod && event.key === "," && !typing(event.target)) {
      event.preventDefault();
      closePanel();
      void openPlace(SETTINGS_INDEX);
      return;
    }
    if (isSearchShortcut(event, platform)) {
      event.preventDefault();
      if (!grid.selection.active) {
        closePanel();
        if (compact) revealDockSearch();
        search.focusAndSelect();
      }
      return;
    }
    if (mod && (event.key === "+" || event.key === "=")) {
      event.preventDefault();
      stepDensity(1);
      return;
    }
    if (mod && (event.key === "-" || event.key === "_")) {
      event.preventDefault();
      stepDensity(-1);
      return;
    }
    if (mod && event.key === "0") {
      event.preventDefault();
      setDensity("normal");
      return;
    }
    if (mod && event.key.toLowerCase() === "a" && !typing(event.target)) {
      event.preventDefault();
      grid.selection.selectAll(grid.visualOrder());
      return;
    }
    if (event.key === "/" && !mod && !typing(event.target)) {
      event.preventDefault();
      if (compact) revealDockSearch();
      search.focus();
    }
  }

  function onWheel(event: WheelEvent) {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    const now = performance.now();
    if (now - lastWheel < WHEEL_STEP_MS) return;
    lastWheel = now;
    stepDensity(event.deltaY < 0 ? 1 : -1);
  }

  function startCapture(id: CaptureId) {
    closePanel();
    if (capture) capture(id);
    else if (id === "note") startNote();
    else captureHost.start(id);
  }

  function go(href: string) {
    closePanel();
    void openPlace(href);
  }
</script>

<svelte:window
  onkeydown={onKeydown}
  onwheel={phonePlatform ? undefined : onWheel}
/>

{#if compact}
  {#if mac}
    <div class="compact-strip">
      <StripGround
        condensed={shellUi.condensed}
        space={context.kind === "space"}
      />
    </div>
  {/if}
  <Dock {context} {scope} {grid} {search} onNote={() => startCapture("note")} />
{:else}
  <TitleRow
    {context}
    {scope}
    {grid}
    {mac}
    {search}
    onNote={() => startCapture("note")}
  />
{/if}

<Stack
  {scope}
  clearance={stackClearance}
  model={search.sealed ? search : undefined}
  hidden={search.passwordMode}
/>

<DensityNote phone={compact} />

{#if compact}
  <BottomSheet
    presentation="sheet"
    title="Add"
    open={shellUi.panel === "capture"}
    onClose={closePanel}
  >
    <div class="px-3 pb-3">
      <CapturePanel onStart={startCapture} />
    </div>
  </BottomSheet>
  <BottomSheet
    presentation="sheet"
    variant="panel"
    title="Nostuva"
    maxHeight={`calc(85dvh + ${LOTUS_METRICS.controls}px)`}
    open={shellUi.panel === "lotus"}
    onClose={closePanel}
  >
    <LotusPanel
      {spaces}
      scope={search.sealed ? null : scope}
      sealed={search.sealed}
      surface="sheet"
      onGo={go}
      onClose={closePanel}
    />
  </BottomSheet>
{:else if shellUi.panel === "scope"}
  <Popover
    label="Spaces"
    panel="scope"
    align="left"
    width={380}
    onClose={closePanel}
  >
    <SpaceTiles {spaces} {scope} onChosen={closePanel} />
  </Popover>
{:else if shellUi.panel === "capture"}
  <Popover
    label="Add"
    panel="capture"
    align="centre"
    width={360}
    onClose={closePanel}
  >
    <CapturePanel onStart={startCapture} />
  </Popover>
{:else if shellUi.panel === "lotus"}
  <Popover
    label="Nostuva"
    panel="lotus"
    align="right"
    width={360}
    flush
    trap
    onClose={closePanel}
  >
    <LotusPanel
      {spaces}
      scope={search.sealed ? null : scope}
      sealed={search.sealed}
      surface="popover"
      onGo={go}
      onClose={closePanel}
    />
  </Popover>
{/if}

<style>
  .compact-strip {
    position: fixed;
    z-index: 30;
    inset: 0 0 auto 0;
    height: var(--titlebar-overlay);
    pointer-events: none;
  }
</style>
