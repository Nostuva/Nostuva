<script lang="ts">
  import { library as libraryStore } from "$lib/library/library.svelte";
  import { onMount, untrack } from "svelte";
  import { page } from "$app/state";
  import { listTrash } from "$lib/commands/trash";
  import { Field } from "$lib/components/Field";
  import { GhostField } from "$lib/components/Ghost";
  import { chooseFieldMemories } from "$lib/components/Field/choose";
  import { motion } from "$lib/motion/prefs.svelte";
  import type { FieldItem, Rect } from "$lib/components/Field/types";
  import { getDb } from "$lib/db";
  import {
    appStatus,
    modelDownloads,
    networkStore,
    syncStore,
    updateStore,
  } from "$runes";
  import { analysisStats } from "$lib/settings/analysisStats.svelte";
  import { enrichmentSettings } from "$lib/settings/enrichmentSettings.svelte";
  import { producerSettingId, SETTING_IDS } from "$lib/settings/catalog";
  import type { PlaceId } from "$lib/settings/places";
  import { choiceById, toggleById } from "$lib/settings/registry";
  import { updateStatusText } from "$lib/settings/updateStatusText";
  import {
    describeDeviceConnection,
    deviceConnection,
    devicePlatformLabel,
  } from "$lib/sync/view";
  import { daysLeft } from "$lib/trash/copy";
  import type { Memory } from "$types";
  import { detectSurge, type AboutMark, type Reading } from "./deep/detect";
  import DeepScene from "./deep/DeepScene.svelte";
  import { createDeepPose, surgeStack } from "./deep/pose";
  import {
    holdSurge,
    releaseSurge,
    startSurge,
    surgeEnvelope,
    surgeState,
  } from "./deep/surge.svelte";
  import { createVeil } from "./deep/veil";
  import { createClearZones, ZONE_SELECTOR } from "./deep/zones";
  import AboutScene from "./fx/AboutScene.svelte";
  import AnalysisFx from "./fx/AnalysisFx.svelte";
  import AnalysisScene from "./fx/AnalysisScene.svelte";
  import BackupLabel from "./fx/BackupLabel.svelte";
  import BackupScene from "./fx/BackupScene.svelte";
  import { conflictPair, MINE_ID, THEIRS_ID } from "./fx/conflictPair.svelte";
  import DevicesFx from "./fx/DevicesFx.svelte";
  import DevicesLabel from "./fx/DevicesLabel.svelte";
  import DevicesScene from "./fx/DevicesScene.svelte";
  import {
    createPoses,
    SYNC_WINDOW_MS,
    type AboutPhase,
    type BackupMode,
    type FieldPlace,
    type Light,
    type World,
  } from "./fx/poses";
  import {
    loadStoredReads,
    memoriesWithStoredText,
    storedReads,
  } from "./fx/reads.svelte";
  import { groupBySimilarity, type Grouping } from "./fx/similarity";
  import {
    noteModelArrival,
    noteSync,
    noteTrashRows,
    placeSignals,
    type ProducerId,
  } from "./fx/signals.svelte";
  import { placeFocus } from "./placeFocus.svelte";
  import TrashFx from "./fx/TrashFx.svelte";
  import TrashScene from "./fx/TrashScene.svelte";
  import { spreadOrder } from "./fx/trashAxis";

  interface Props {
    place: FieldPlace;
    hover?: PlaceId | null;
    mode?: "full" | "deep";
    scope?: () => HTMLElement | null;
  }

  let { place, hover = null, mode = "full", scope }: Props = $props();

  const deep = $derived(mode === "deep");

  const PRODUCER_IDS: ProducerId[] = [
    "color",
    "embedding",
    "ocr",
    "tag_synthesis",
  ];
  const READ_PREVIEW_MS = 2400;
  const STORED_TEXT_CARDS = 8;
  const DONE_STACK_MS = 2200;
  const VERIFY_STACK_MS = 1400;
  const UNFOLD_MS = 1200;
  const LEAN = 0.22;
  const MAX_LIGHTS = 5;
  const DEEP_CARDS = 14;
  const GHOST_GAIN = { full: 0.85, deep: 0.5 };

  const toggles = Object.fromEntries(
    PRODUCER_IDS.map(id => [id, toggleById(producerSettingId(id))]),
  ) as Record<ProducerId, ReturnType<typeof toggleById>>;
  const concurrencySetting = choiceById(SETTING_IDS.concurrency);

  const previewing = $derived(place === "index" ? hover : null);
  const wants = (id: PlaceId) => place === id || previewing === id;
  const smooth = (v: number) => {
    const c = Math.min(1, Math.max(0, v));
    return c * c * (3 - 2 * c);
  };

  let items = $state<FieldItem[]>([]);
  let grouping = $state<Grouping | null>(null);
  let groupedFor = "";
  let storedTextIds = $state<string[]>([]);
  let runningIds = $state<string[]>([]);
  let previewingReads = $state(false);

  /** The field shows the newest few of each kind; 40 each leaves room for ineligible ones. */
  const FIELD_POOL_PER_KIND = 40;
  const shownIds = $derived(new Set(items.map(item => item.id)));
  const poolIds = $derived(
    page.data.memories
      ? []
      : libraryStore.newestPerKind(FIELD_POOL_PER_KIND, storedTextIds),
  );
  $effect(() => {
    void libraryStore.ensure();
    libraryStore.want("places", poolIds);
    return () => libraryStore.release("places");
  });
  const library = $derived(
    page.data.memories ??
      poolIds
        .map(id => libraryStore.card(id))
        .filter((memory): memory is Memory => memory !== undefined),
  );
  const concurrency = $derived(Number(concurrencySetting.get()) || 1);

  const trashMemories = $derived.by(() => {
    if (!wants("trash")) return [];
    const seen = new Set<string>();
    const out: Memory[] = [];
    for (const entry of [
      ...spreadOrder(
        [...placeSignals.trashRows].sort((a, b) => a.days - b.days),
      ),
      ...Object.values(placeSignals.lifted),
      ...Object.values(placeSignals.gone),
    ]) {
      if (!seen.has(entry.memory.id)) {
        seen.add(entry.memory.id);
        out.push(entry.memory);
      }
    }
    return out;
  });

  const pairMemories = $derived.by(() => {
    if (!wants("devices")) return [];
    const view = conflictPair.view;
    return [view?.mine?.memory, view?.theirs?.memory].filter(
      (memory): memory is Memory => !!memory,
    );
  });

  const fieldMemories = $derived([
    ...pairMemories,
    ...trashMemories,
    ...library,
  ]);

  const prefer = $derived([
    ...pairMemories.map(memory => memory.id),
    ...trashMemories.map(memory => memory.id),
    ...storedTextIds,
  ]);

  const ghostSurge = (now: number) =>
    surgeEnvelope(now - surgeState.at, surgeState.held);
  let ghost: ReturnType<typeof GhostField> | undefined = $state();

  const fieldCards = $derived(
    deep
      ? chooseFieldMemories(fieldMemories, { limit: DEEP_CARDS, prefer })
      : fieldMemories,
  );

  const lights = $derived.by<Light[]>(() =>
    syncStore.devices
      .filter(device => !device.isCurrent)
      .slice(0, MAX_LIGHTS)
      .map(device => {
        const connection = deviceConnection(
          device,
          syncStore.status.peerConnections,
        );
        return {
          id: `device-${device.deviceIndex}`,
          name: device.deviceName,
          note: describeDeviceConnection(connection, device.lastSeenAt),
          relayed:
            connection.kind === "connected" && connection.path === "relayed",
        };
      }),
  );

  const self = $derived(syncStore.devices.find(device => device.isCurrent));
  const offWifi = $derived(
    networkStore.onlyOnWifi && networkStore.state?.network === "cellular",
  );
  const syncing = $derived(syncStore.status.state === "syncing");

  const readingIds = $derived.by(() => {
    const present = new Set(items.map(item => item.id));
    if (!(previewingReads || placeSignals.readPreview))
      return new Set<string>();
    const live = runningIds.filter(id => present.has(id)).slice(0, concurrency);
    if (live.length > 0) return new Set(live);
    return new Set(
      items
        .filter(item => item.memory.type === "image")
        .sort((a, b) => a.rank - b.rank)
        .slice(0, concurrency)
        .map(item => item.id),
    );
  });

  const aboutPhase = $derived<AboutPhase>(
    updateStore.status === "available"
      ? "available"
      : updateStore.status === "downloading" ||
          updateStore.status === "installing"
        ? "installing"
        : "current",
  );
  const aboutLine = $derived(
    aboutPhase === "available"
      ? `Version ${updateStore.available?.version} available`
      : updateStatusText({
          status: updateStore.status,
          version: updateStore.available?.version,
          waiting: networkStore.isWaiting("updateDownload"),
          canCheck: updateStore.canCheck,
        }) || "Up to date",
  );

  const modelFiles = $derived(
    modelDownloads.status.flatMap(group => group.files),
  );
  const modelsPresent = $derived(
    modelFiles.filter(file => file.present).length,
  );
  const backupMode = $derived<BackupMode>(
    placeSignals.exportPhase === "running"
      ? "export"
      : placeSignals.exportPhase === "done"
        ? "exported"
        : placeSignals.restorePhase === "verifying"
          ? "verify"
          : placeSignals.restorePhase === "unfolding"
            ? "unfold"
            : "idle",
  );

  function stackAt(now: number) {
    const elapsed = now - placeSignals.backupAt;
    switch (backupMode) {
      case "export":
        return smooth(elapsed / DONE_STACK_MS);
      case "exported":
        return 1;
      case "verify":
        return smooth(elapsed / VERIFY_STACK_MS);
      case "unfold":
        return 1 - smooth(elapsed / UNFOLD_MS);
      default:
        return placeSignals.backupFocus ? LEAN : 0;
    }
  }

  const world: World = {
    analysis: {
      on: id => toggles[id].get(),
      preview: () => placeSignals.producer,
      reading: () => readingIds,
      grouping: () => grouping,
      reads: id => storedReads(id),
    },
    devices: {
      lights: () => lights,
      syncAt: () => placeSignals.syncAt,
      syncUntil: () =>
        syncing ? Infinity : placeSignals.syncAt + SYNC_WINDOW_MS,
      offWifi: () => offWifi,
      pair: () => conflictPair.view,
      focus: () => placeSignals.deviceFocus,
    },
    trash: {
      rows: () => placeSignals.trashRows,
      shown: () => shownIds,
      hover: () => placeSignals.trashHover,
      confirm: () => placeSignals.trashConfirm,
      lifted: () => placeSignals.lifted,
      gone: () => placeSignals.gone,
    },
    backup: { stack: stackAt },
    about: { phase: () => aboutPhase },
  };

  const surgeAboutPhase = $derived<AboutPhase>(
    surgeState.id === "available" || surgeState.id === "current"
      ? surgeState.id
      : "installing",
  );

  const surgeWorld: World = {
    ...world,
    devices: {
      ...world.devices,
      syncAt: () => surgeState.at,
      syncUntil: () => Infinity,
      offWifi: () => (surgeState.kind === "net" ? surgeState.on : offWifi),
    },
    backup: { stack: now => surgeStack(surgeState, now) },
    about: { phase: () => surgeAboutPhase },
  };

  $effect(() => {
    if (previewing) untrack(() => ghost?.pulse());
  });

  const poses = createPoses(world);
  const zones = createClearZones(() => scope?.());
  const deepPose = createDeepPose({
    poses,
    surgePoses: createPoses(surgeWorld),
    surge: () => surgeState,
    zones,
    reads: id => storedReads(id),
    lifted: () => placeSignals.lifted,
    gone: () => placeSignals.gone,
  });
  const pose = $derived(deep ? deepPose : poses.poseOf(place, previewing));
  const veil = createVeil(
    () => motion.reduced,
    () => surgeState,
  );

  const clustered = $derived(
    !!grouping && placeSignals.producer === "embedding",
  );

  const revision = $derived(
    [
      place,
      previewing,
      PRODUCER_IDS.map(id => toggles[id].get()).join(""),
      placeSignals.producer,
      [...readingIds].join(","),
      placeSignals.readPreview,
      grouping ? grouping.group.size : 0,
      lights.map(light => light.id).join(","),
      offWifi,
      placeSignals.syncAt,
      placeSignals.deviceFocus,
      placeSignals.trashRows.map(row => `${row.id}${row.days}`).join(","),
      placeSignals.trashHover,
      placeSignals.trashConfirm,
      Object.keys(placeSignals.lifted).join(","),
      Object.keys(placeSignals.gone).join(","),
      backupMode,
      placeSignals.backupFocus,
      aboutPhase,
      conflictPair.view?.headline,
    ].join("|"),
  );

  const probe = import.meta.env.DEV
    ? (ms: number) =>
        (
          window as unknown as { __placeFrame?: (ms: number) => void }
        ).__placeFrame?.(ms)
    : undefined;

  async function refreshTrash() {
    try {
      const rows = await listTrash();
      const now = Date.now();
      noteTrashRows(
        rows.map(memory => ({
          id: memory.id,
          days: daysLeft(memory.deleted_at, now),
          memory: { ...memory, deleted_at: undefined },
        })),
      );
    } catch {
      noteTrashRows([]);
    }
  }

  async function refreshRunning() {
    try {
      const db = await getDb();
      const rows = await db.select<{ memory_id: string }[]>(
        "SELECT DISTINCT memory_id FROM enrichment_jobs WHERE status = 'running'",
      );
      runningIds = rows.map(row => row.memory_id);
    } catch {
      runningIds = [];
    }
  }

  onMount(() => {
    void memoriesWithStoredText(STORED_TEXT_CARDS).then(ids => {
      storedTextIds = ids;
    });
  });

  $effect(() => {
    if (!wants("trash")) return;
    void appStatus.trashCount;
    untrack(() => void refreshTrash());
  });

  $effect(() => {
    if (!wants("devices")) return;
    void syncStore.status.conflictCount;
    untrack(() => void conflictPair.load());
  });

  $effect(() => {
    void analysisStats.value?.running;
    if (!wants("analysis")) return;
    untrack(() => void refreshRunning());
  });

  $effect(() => {
    if (!(wants("analysis") || place === "index")) return;
    const ids = items.map(item => item.id);
    untrack(() => void loadStoredReads(ids));
  });

  $effect(() => {
    if (!wants("analysis")) return;
    const active = placeSignals.producer
      ? placeSignals.producer === "embedding"
      : toggles.embedding.get();
    if (!active || items.length === 0) return;
    const signature = items.map(item => item.id).join(",");
    if (signature === groupedFor) return;
    groupedFor = signature;
    const snapshot = items;
    void groupBySimilarity(snapshot).then(result => {
      if (groupedFor === signature) grouping = result;
    });
  });

  let seenConcurrency = 0;
  let previewTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const count = concurrency;
    untrack(() => {
      if (seenConcurrency > 0 && count !== seenConcurrency) {
        previewingReads = true;
        clearTimeout(previewTimer);
        previewTimer = setTimeout(
          () => (previewingReads = false),
          READ_PREVIEW_MS,
        );
      }
      seenConcurrency = count;
    });
  });

  $effect(() => {
    if (syncing) untrack(() => noteSync());
  });

  let seenModels = -1;
  $effect(() => {
    const count = modelsPresent;
    untrack(() => {
      if (seenModels >= 0 && count > seenModels) noteModelArrival();
      seenModels = count;
    });
  });

  const aboutMark = $derived<AboutMark>(
    updateStore.status === "checking" ? "checking" : aboutPhase,
  );

  const reading = (): Reading => ({
    place,
    hover: previewing ?? "",
    producers: enrichmentSettings.loaded
      ? Object.fromEntries(PRODUCER_IDS.map(id => [id, toggles[id].get()]))
      : {},
    models:
      modelFiles.length === 0
        ? -1
        : modelsPresent + (modelDownloads.isDownloading ? 0.5 : 0),
    syncAt: placeSignals.syncAt,
    wifi: networkStore.state
      ? { network: networkStore.state.network, only: networkStore.onlyOnWifi }
      : null,
    lifted: Object.keys(placeSignals.lifted),
    gone: Object.keys(placeSignals.gone),
    confirm: placeSignals.trashConfirm,
    exporting: placeSignals.exportPhase === "running",
    verifying: placeSignals.restorePhase === "verifying",
    unfolding: placeSignals.restorePhase === "unfolding",
    about: aboutMark,
  });

  let before: Reading | undefined;
  $effect(() => {
    if (!deep) return;
    const now = reading();
    untrack(() => {
      const trigger = before ? detectSurge(before, now) : null;
      before = now;
      if (trigger) {
        startSurge(trigger.kind, trigger.place, trigger.id, trigger.on);
      }
    });
  });

  $effect(() => {
    if (!deep) return;
    const pressed = placeFocus.pressed;
    untrack(() => (pressed ? holdSurge() : releaseSurge()));
  });

  onMount(() => {
    if (!deep) return;
    const stale = () => zones.markDirty();
    window.addEventListener("scroll", stale, { capture: true, passive: true });
    window.addEventListener("resize", stale);
    return () => {
      window.removeEventListener("scroll", stale, { capture: true });
      window.removeEventListener("resize", stale);
    };
  });

  const deepFrame = (ms: number) => {
    const began = performance.now();
    veil.tick(began);
    probe?.(ms + performance.now() - began);
  };

  const sceneAt = $derived<FieldPlace>(
    deep && surgeState.kind === "place"
      ? (surgeState.place as FieldPlace)
      : previewing === "analysis"
        ? "analysis"
        : place,
  );
  const sceneSurge = $derived(deep ? surgeState : null);
  const sceneOffWifi = $derived(
    sceneSurge?.kind === "net" ? sceneSurge.on : offWifi,
  );
  const scenePhase = $derived<AboutPhase>(
    sceneSurge?.kind === "check" ? surgeAboutPhase : aboutPhase,
  );
  const pulseAt = $derived(
    sceneSurge?.kind === "models"
      ? Math.max(sceneSurge.at, placeSignals.arrivedAt)
      : undefined,
  );
  const onlyProducer = $derived(
    sceneSurge?.kind === "analysis" ? (sceneSurge.id as ProducerId) : undefined,
  );
</script>

{#snippet sceneOf(shown: FieldPlace, rect: Rect)}
  {#if shown === "analysis"}
    <AnalysisScene {rect} {clustered} {pulseAt} />
  {:else if shown === "devices"}
    <DevicesScene
      {rect}
      selfName={self?.deviceName ?? "This device"}
      selfNote={self ? devicePlatformLabel(self.devicePlatform) : ""}
      {lights}
      offWifi={sceneOffWifi}
    />
  {:else if shown === "trash"}
    <TrashScene {rect} />
  {:else if shown === "backup"}
    <BackupScene {rect} mode={backupMode} lean={!!placeSignals.backupFocus} />
  {:else if shown === "about" && (aboutMark === "checking" || scenePhase === "installing")}
    <AboutScene
      {rect}
      phase={scenePhase}
      version={updateStore.currentVersion ?? ""}
      line={aboutLine}
    />
  {/if}
{/snippet}

{#if fieldMemories.length === 0}
  <GhostField
    bind:this={ghost}
    region
    clear={deep ? ZONE_SELECTOR : ""}
    gain={deep ? GHOST_GAIN.deep : GHOST_GAIN.full}
    surge={ghostSurge}
  />
{/if}

<Field
  memories={fieldCards}
  {pose}
  {prefer}
  {revision}
  frame={deep ? deepFrame : probe}
  onitems={list => (items = list)}
>
  {#snippet scene(rect: Rect)}
    {#if deep}
      <DeepScene attach={veil.attach}>
        {@render sceneOf(sceneAt, rect)}
      </DeepScene>
    {:else}
      {@render sceneOf(sceneAt, rect)}
    {/if}
  {/snippet}
  {#snippet above(rect: Rect)}
    {#if !deep}
      {#if place === "backup"}
        <BackupLabel {rect} mode={backupMode} />
      {:else if place === "devices"}
        <DevicesLabel {rect} />
      {/if}
    {/if}
  {/snippet}
  {#snippet overlay(item: FieldItem)}
    {#if place === "analysis"}
      <AnalysisFx
        {item}
        {world}
        reading={readingIds.has(item.id)}
        only={onlyProducer}
      />
    {:else if place === "devices" && (item.id === MINE_ID || item.id === THEIRS_ID)}
      <DevicesFx {item} />
    {:else if place === "trash"}
      <TrashFx {item} ringOnly={deep} />
    {/if}
  {/snippet}
</Field>
