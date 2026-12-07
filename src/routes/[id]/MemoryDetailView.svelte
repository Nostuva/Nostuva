<script lang="ts">
  import { library } from "$lib/library/library.svelte";
  import { onMount, tick, untrack, type Component } from "svelte";
  import { on } from "svelte/events";
  import {
    beforeNavigate,
    goto,
    onNavigate,
    invalidate,
  } from "$app/navigation";
  import { error, info } from "@tauri-apps/plugin-log";
  import { Icon } from "$components";
  import { info as infoIcon } from "$icons";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { readsPdfInline } from "$lib/pdf/isPdfReader";
  import { overlayTitlebar } from "$lib/utils/titlebar";

  import {
    MemoryBackground,
    MemoryTopBar,
    MemoryBottomBar,
    MemoryInfoSheet,
    CounterCalendarSheet,
    FloatingPanel,
    DebugPanel,
    NoteDetail,
    CounterDetail,
    LinkDetail,
    MediaDetail,
    FileDetail,
    VoiceDetail,
  } from "$components";
  import { createKineticSumiController } from "$animations/kineticSumiState.svelte";
  import { sessionRelockSpace } from "$lib/commands";
  import { memoryStore } from "$lib/memoryStore";
  import { notice } from "$lib/runes/activity.svelte";
  import {
    sessionSpaces,
    sessionSpaceMemoryIds,
    taskSelection,
    taskSchedulesStore,
  } from "$runes";
  import { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";
  import { backClickHandler } from "$lib/utils";
  import {
    clearCounterCalendarRequest,
    counterCalendar,
  } from "$lib/runes/counterCalendar.svelte";
  import { writingSpace } from "$lib/components/Note/writingSpace.svelte";
  import { noteChrome } from "$lib/components/Note/noteChrome.svelte";
  import { usePageActions } from "$lib/contextMenu/menuState.svelte";
  import TaskConfigSheet from "$lib/components/MemoryDetail/tasks/TaskConfigSheet.svelte";
  import type { AnimationBackground } from "$animations";
  import type { DetailData } from "$lib/memoryStore/detailData";
  import type { MemoryList } from "$lib/utils/memoryNeighbours";
  import type { VaultPeek } from "$lib/runes/memoryPaging.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import {
    consumePagingArrival,
    createMemoryPaging,
  } from "$lib/runes/memoryPaging.svelte";
  import { listUrlFor, recallMemoryList } from "$lib/utils/memoryListContext";
  import {
    firstPicture,
    peekThumbnailOf,
    warmNeighbourPicture,
    warmSceneStill,
  } from "$lib/scene/warmStill";
  import { paintThumbnail, thumbnailMissing } from "$lib/scene/stillCache";
  import RestoringBanner from "$lib/components/Protected/RestoringBanner.svelte";
  import {
    loadDocumentDetail,
    loadedDocumentDetail,
  } from "$lib/scene/stageModules";
  import {
    dashboardList,
    resolveMemoryList,
  } from "$lib/utils/memoryNeighbours";

  interface DetailNavigation {
    list: () => MemoryList | null;
    href: (id: string) => string;
    backHref: string;
    vaultPeek?: (id: string) => VaultPeek | null;
  }

  let {
    data,
    navigation,
  }: {
    data: DetailData;
    navigation?: DetailNavigation;
  } = $props();

  const store = memoryStore();

  const persistence = untrack(
    () =>
      new MemoryPersistenceController(
        data.memory.id,
        {
          title: data.memory.title,
          body: data.memory.body,
          description: data.memory.description,
          source_url: data.memory.source_url,
          source_kind: data.memory.source_kind,
          payload_json: data.memory.payload_json,
        },
        { ...store.saveTiming, writer: store.writer },
      ),
  );

  export function currentValues() {
    return persistence.currentValues();
  }

  export function flushEdits() {
    return persistence.flushNow().then(() => !persistence.isDirty);
  }

  let shell = $state<HTMLElement>();
  const arrivedByPaging = consumePagingArrival();

  const paging = untrack(() =>
    createMemoryPaging({
      currentId: () => data.memory.id,
      list:
        navigation?.list ??
        (() =>
          resolveMemoryList(
            recallMemoryList(),
            data.memory.id,
            dashboardList(
              data.memoryIds ??
                data.memories?.map(memory => memory.id) ??
                library.ids(),
            ),
          )),
      href: navigation?.href ?? (id => `/${id}`),
      surface: () => shell,
      eagerPreload: arrivedByPaging,
      onNeighbour: id =>
        warmNeighbourPicture(
          library.card(id) ??
            (data.memories ?? []).find(memory => memory.id === id),
        ),
      claimPicture: page =>
        firstPicture(page as unknown as Parameters<typeof firstPicture>[0]),
      onPreloaded: page =>
        warmSceneStill(page as unknown as Parameters<typeof warmSceneStill>[0]),
      ...(navigation?.vaultPeek
        ? { preload: false, vaultPeek: navigation.vaultPeek }
        : {}),
    }),
  );
  const backHref = $derived(
    navigation?.backHref ?? listUrlFor(data.memory.id) ?? "/",
  );

  const kineticSumi = createKineticSumiController();
  const kineticSumiLoadDelayMs = untrack(() =>
    data.memory.type === "note" ? 1200 : 360,
  );

  const detailComponents: Record<string, Component<any>> = {
    note: NoteDetail,
    counter: CounterDetail,
    link: LinkDetail,
    image: MediaDetail,
    video: MediaDetail,
    file: FileDetail,
    voice: VoiceDetail,
    audio: VoiceDetail,
  };

  // --- state ---
  let activeBackground = $state<AnimationBackground | null>(null);
  let infoOpen = $state(false);
  let playback =
    $state<
      import("$lib/components/MemoryDetail/sections/infoMetadata").PlaybackFacts
    >();
  let calendarOpen = $state(false);
  let pdfPageNavOpen = $state(false);
  let debugOpen = $state(false);
  let kineticSumiComponent = $state<Promise<
    typeof import("$animations/KineticSumi.svelte")
  > | null>(null);
  let kineticSumiLoadScheduled = false;
  let kineticSumiLoadAnimationFrameId: number | null = null;
  let kineticSumiIdleCallbackId: number | null = null;
  let kineticSumiLoadTimeoutId: ReturnType<typeof setTimeout> | null = null;
  let isMounted = false;
  let isPinning = $state(false);

  const isNote = $derived(data.memory.type === "note");
  const pdfReader = $derived(readsPdfInline(data.memory));
  const documentReady = loadedDocumentDetail();
  let DocumentDetail = $state(documentReady);
  let documentFailed = $state(false);
  if (untrack(() => data.memory.type) === "document" && !documentReady)
    loadDocumentDetail().then(
      module => (DocumentDetail = module.default),
      () => (documentFailed = true),
    );
  const pdfShellPage = $derived.by(() => {
    if (!pdfReader) return null;
    const url = peekThumbnailOf(data.memory);
    return url && !thumbnailMissing(url) ? url : null;
  });
  const opensOnPicture = $derived(
    data.memory.type === "image" || data.memory.type === "video" || pdfReader,
  );
  const immersive = $derived(
    !pdfReader &&
      formFactor.short &&
      ["image", "video", "document"].includes(data.memory.type),
  );
  const isCounter = $derived(data.memory.type === "counter");
  const isManualCounter = $derived(
    isCounter && data.counterMeta?.kind === "increase_manual",
  );

  const floorChrome = $derived(
    isCounter &&
      (data.counterMeta?.kind === "decrease" ||
        data.counterMeta?.kind === "increase_auto"),
  );

  const isPinned = $derived(!!data.memory.is_pinned);

  useLayer(
    "select",
    () => taskSelection.active,
    () => taskSelection.clear(),
  );

  $effect(() => {
    if (counterCalendar.requestedDate) calendarOpen = true;
  });

  function closeCounterCalendar() {
    calendarOpen = false;
    clearCounterCalendarRequest();
  }

  $effect(() => {
    if (!isNote) return;
    taskSchedulesStore.seed(data.memory.id, data.schedules);
  });

  const DetailComponent = $derived(
    data.memory.type === "document"
      ? null
      : (detailComponents[data.memory.type] ?? NoteDetail),
  );

  const notePageProps = $derived({
    isPinned,
    isPinning,
    backHref: navigation?.backHref ?? "/",
    onBack: backClickHandler(backHref),
    onTogglePin: handleTogglePin,
    eagerEditor: arrivedByPaging,
  });

  const counterDock = $derived({
    isPinned,
    isPinning,
    infoOpen,
    onTogglePin: handleTogglePin,
    onInfo: () => (infoOpen = !infoOpen),
  });

  const sharedMemoryProps = $derived({
    memory: data.memory,
    tags: data.tags,
    tagMetas: data.tagMetas,
    autoTags: data.autoTags,
    todoMeta: data.todoMeta,
    persistence,
    ...(data.memory.type === "counter" && data.counterMeta
      ? { counterMeta: data.counterMeta, counterEntries: data.counterEntries }
      : {}),
  });

  const owningSpaceId = $derived.by(() => {
    for (const [spaceId, ids] of sessionSpaceMemoryIds) {
      if (ids.has(data.memory.id)) return spaceId;
    }
    return null;
  });

  async function handleTogglePin() {
    if (isPinning) return;
    isPinning = true;
    try {
      await store.setPinned(data.memory.id, !isPinned);
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      void error(`Failed to toggle pin for [${data.memory.id}]: ${message}`);
      notice.error("Couldn't update the pin");
    } finally {
      isPinning = false;
    }
  }

  async function openInfoAt(spot?: "spaces") {
    if (isNote) {
      noteChrome.openPanel(
        spot ? { section: "note", spot } : { section: "note" },
      );
      return;
    }
    infoOpen = true;
    if (!spot) return;
    await tick();
    document
      .querySelector(".spaces-section")
      ?.scrollIntoView({ block: "start", behavior: "smooth" });
  }

  async function moveToTrash() {
    try {
      await persistence.flushNow();
      persistence.discardPendingChanges();
      await store.trash(data.memory.id);
      noteChrome.closePanel({ keyboard: false });
      await goto(
        store.sealed ? store.home : (listUrlFor(data.memory.id) ?? "/"),
      );
    } catch (failure) {
      void error(
        `Failed to move memory [${data.memory.id}] to Trash: ${String(failure)}`,
      );
      notice.error(
        "Couldn't move it to Trash",
        store.sealed ? undefined : String(failure),
      );
    }
  }

  usePageActions(() => ({
    pinned: isPinned,
    togglePin: isPinning ? null : handleTogglePin,
    spaces: store.allows("spaces") ? () => openInfoAt("spaces") : null,
    info: () => openInfoAt(),
    trash: moveToTrash,
  }));

  function report(failure: unknown) {
    const detail =
      failure instanceof Error
        ? (failure.stack ?? failure.message)
        : JSON.stringify(failure, Object.getOwnPropertyNames(failure ?? {}));
    console.error(detail);
    void error(`The document page failed to render: ${detail}`);
  }

  function closeInfo() {
    infoOpen = false;
  }

  function setActiveBackground(background: AnimationBackground | null) {
    activeBackground = background;
    if (background === "kinetic-sumi") {
      scheduleKineticSumiLoad();
    }
  }

  function scheduleKineticSumiLoad() {
    if (
      !isMounted ||
      kineticSumiComponent !== null ||
      kineticSumiLoadScheduled
    ) {
      return;
    }
    kineticSumiLoadScheduled = true;
    kineticSumiLoadAnimationFrameId = window.requestAnimationFrame(() => {
      kineticSumiLoadAnimationFrameId = null;
      kineticSumiLoadTimeoutId = globalThis.setTimeout(() => {
        kineticSumiLoadTimeoutId = null;
        queueKineticSumiImport();
      }, kineticSumiLoadDelayMs);
    });
  }

  function queueKineticSumiImport() {
    const startImport = () => {
      if (!isMounted || kineticSumiComponent !== null) return;
      if (import.meta.env.DEV)
        kineticSumiComponent = import("$animations/KineticSumi.svelte");
    };
    const requestIdleCallback = (
      window as { requestIdleCallback?: typeof window.requestIdleCallback }
    ).requestIdleCallback;
    if (requestIdleCallback) {
      kineticSumiIdleCallbackId = requestIdleCallback.call(
        window,
        function handleKineticSumiIdleLoad() {
          kineticSumiIdleCallbackId = null;
          startImport();
        },
        { timeout: 1200 },
      );
      return;
    }
    startImport();
  }

  onNavigate(async navigation => {
    if (store.sealed || !owningSpaceId) return;
    const toPath = navigation.to?.url?.pathname ?? "";
    const slug = sessionSpaces.get(owningSpaceId);
    const isGoingToSpace = toPath === `/spaces/${slug}`;
    const toIdMatch = toPath.match(/^\/([^/]+)$/);
    const isGoingToSiblingMemory =
      toIdMatch?.[1] &&
      sessionSpaceMemoryIds.get(owningSpaceId)?.has(toIdMatch[1]);
    if (!isGoingToSpace && !isGoingToSiblingMemory) {
      try {
        await sessionRelockSpace(owningSpaceId);
        await invalidate("spaces:list");
      } catch (e) {
        console.error("Session relock failed:", e);
      } finally {
        sessionSpaces.delete(owningSpaceId);
        sessionSpaceMemoryIds.delete(owningSpaceId);
      }
    }
  });

  beforeNavigate(() => {
    void persistence.flushNow();
  });

  onMount(() => {
    isMounted = true;

    function handleVisibilityChange() {
      if (document.hidden) void persistence.flushNow();
    }
    const offVisibilityChange = on(
      document,
      "visibilitychange",
      handleVisibilityChange,
    );

    return () => {
      isMounted = false;
      if (kineticSumiLoadAnimationFrameId !== null) {
        window.cancelAnimationFrame(kineticSumiLoadAnimationFrameId);
      }
      const cancelIdleCallback = (
        window as { cancelIdleCallback?: typeof window.cancelIdleCallback }
      ).cancelIdleCallback;
      if (kineticSumiIdleCallbackId !== null && cancelIdleCallback) {
        cancelIdleCallback.call(window, kineticSumiIdleCallbackId);
      }
      if (kineticSumiLoadTimeoutId !== null) {
        globalThis.clearTimeout(kineticSumiLoadTimeoutId);
      }
      offVisibilityChange();
      persistence.destroy();
      writingSpace.reset();
      taskSelection.clear();
      taskSchedulesStore.reset();
    };
  });
</script>

<!-- Background layer -->
<MemoryBackground
  memory={data.memory}
  counterMeta={data.counterMeta}
  override={isNote ? activeBackground : null}
  {kineticSumi}
  {kineticSumiComponent}
/>

<svelte:window onkeydown={paging.onKeydown} />

<!-- Main shell -->
<section
  bind:this={shell}
  class={[
    "safe-area-inset-padding relative z-10 flex size-full flex-col overflow-hidden",
    isNote ? "note-detail-keyboard-surface" : !pdfReader && "px-4",
    arrivedByPaging && "arrived-by-paging",
    floorChrome && "pointer-events-none",
  ]}
  style:padding-bottom={pdfReader ? "0" : undefined}
  style:padding-top={pdfReader && overlayTitlebar ? "0" : undefined}
  style:--pdf-top-inset={pdfReader && overlayTitlebar && formFactor.compact
    ? "48px"
    : undefined}
>
  {#if !isNote && !pdfReader}
    <MemoryTopBar
      {isPinned}
      {isPinning}
      overlay={immersive}
      afterBookmark={immersive ? immersiveInfo : undefined}
      backOnly={floorChrome}
      backHref={navigation?.backHref}
      onBack={backClickHandler(backHref)}
      onTogglePin={handleTogglePin}
    />
  {/if}
  <RestoringBanner memory={data.memory} />
  <article
    class={[
      "emerge-animation flex w-full flex-1 text-[#E4E4E7]",
      opensOnPicture && "picture-entry",
      arrivedByPaging && "arrived-by-paging",
      isNote ? "min-h-0 overflow-clip" : !floorChrome && "overflow-hidden",
      floorChrome && "passthrough",
    ]}
  >
    {#if DetailComponent}
      <DetailComponent
        {...sharedMemoryProps}
        {...isNote ? notePageProps : {}}
        {...["video", "voice"].includes(data.memory.type)
          ? {
              onPlaybackFacts: (facts: NonNullable<typeof playback>) => {
                playback = facts;
              },
            }
          : {}}
        {...floorChrome ? { dock: counterDock } : {}}
      />
    {:else if data.memory.type === "document"}
      <svelte:boundary onerror={failure => report(failure)}>
        {#if DocumentDetail}
          <DocumentDetail
            memory={data.memory}
            tags={data.tags}
            tagMetas={data.tagMetas}
            autoTags={data.autoTags}
            todoMeta={data.todoMeta}
            {persistence}
            bind:pageNavOpen={pdfPageNavOpen}
            reader={pdfReader
              ? {
                  backHref: navigation?.backHref ?? "/",
                  onBack: backClickHandler(backHref),
                  isPinned,
                  isPinning,
                  onTogglePin: handleTogglePin,
                  infoOpen,
                  onInfo: () => (infoOpen = !infoOpen),
                }
              : undefined}
          />
        {:else if documentFailed}
          <FileDetail
            memory={data.memory}
            tags={data.tags}
            tagMetas={data.tagMetas}
            autoTags={data.autoTags}
            todoMeta={data.todoMeta}
            {persistence}
          />
        {:else if pdfShellPage}
          <div class="pdf-shell" aria-hidden="true">
            <canvas
              class="pdf-shell-page"
              {@attach paintThumbnail(pdfShellPage)}
            ></canvas>
          </div>
        {:else}
          <div class="detail-loading-shell" aria-hidden="true"></div>
        {/if}
        {#snippet failed()}
          <FileDetail
            memory={data.memory}
            tags={data.tags}
            tagMetas={data.tagMetas}
            autoTags={data.autoTags}
            todoMeta={data.todoMeta}
            {persistence}
          />
        {/snippet}
      </svelte:boundary>
    {/if}
  </article>

  <!-- Bottom bar (non-note types) -->
  {#if !isNote && !immersive && !floorChrome && !pdfReader}
    <MemoryBottomBar
      memory={data.memory}
      counterMeta={data.counterMeta}
      bind:infoOpen
      bind:calendarOpen
      bind:pdfPageNavOpen
    />
  {/if}
</section>

{#snippet immersiveInfo()}
  <button
    type="button"
    class="flex size-11 items-center justify-center border border-(--nk-amber)/30 text-(--nk-amber)"
    aria-expanded={infoOpen}
    aria-label="Memory info"
    onclick={() => (infoOpen = !infoOpen)}
  >
    <Icon icon={infoIcon} class="size-5" />
  </button>
{/snippet}

<!-- Info sheet (every memory type except notes) -->
{#if !isNote}
  <MemoryInfoSheet
    open={infoOpen}
    memory={data.memory}
    tags={data.tags}
    autoTags={data.autoTags}
    todoMeta={data.todoMeta}
    counterMeta={data.counterMeta}
    counterEntries={data.counterEntries ?? []}
    {playback}
    {persistence}
    onClose={closeInfo}
  />
{/if}

<!-- Task repeat/reminder configuration -->
{#if isNote && store.allows("reminders")}
  <TaskConfigSheet
    open={taskSelection.configOpen && taskSelection.memoryId === data.memory.id}
    memoryId={data.memory.id}
    scope={taskSelection.configScope}
    taskItemIds={[...taskSelection.selectedIds]}
    onBeforeSave={() => persistence.flushNow()}
    onClose={() => taskSelection.closeConfig()}
  />
{/if}

<!-- Counter calendar sheet (manual only) -->
{#if isManualCounter && data.counterMeta && data.counterEntries}
  <CounterCalendarSheet
    open={calendarOpen}
    memoryId={data.memory.id}
    counterMeta={data.counterMeta}
    counterEntries={data.counterEntries}
    initialDate={counterCalendar.requestedDate}
    onClose={closeCounterCalendar}
  />
{/if}

<!-- Debug panel (dev only) -->
{#if import.meta.env.DEV && store.allows("debugPanel")}
  <FloatingPanel open={debugOpen} onClose={() => (debugOpen = false)}>
    <DebugPanel
      {...sharedMemoryProps}
      activeBackground={activeBackground ?? "fog"}
      onBackgroundChange={setActiveBackground}
    />
  </FloatingPanel>
{/if}

<style>
  .pdf-shell {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .pdf-shell-page {
    position: absolute;
    top: calc(24px + var(--pdf-top-inset, 0px));
    left: 0;
    width: 100%;
    height: auto;
    border-radius: 14px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.3);
  }

  .detail-loading-shell {
    width: 100%;
    min-height: 18rem;
    border-radius: 1.5rem;
    background:
      linear-gradient(
        90deg,
        transparent,
        rgba(255, 255, 255, 0.04),
        transparent
      ),
      rgba(12, 18, 28, 0.78);
    background-size:
      180% 100%,
      auto;
    animation: detail-loading-shimmer 1200ms ease-in-out infinite;
  }

  @keyframes detail-loading-shimmer {
    from {
      background-position:
        120% 0,
        0 0;
    }
    to {
      background-position:
        -80% 0,
        0 0;
    }
  }

  .emerge-animation {
    animation: emerge-from-fog 700ms cubic-bezier(0.16, 1, 0.3, 1) 150ms both;
    pointer-events: auto;
  }

  .emerge-animation.passthrough {
    pointer-events: none;
  }

  .emerge-animation.arrived-by-paging,
  .arrived-by-paging :global(.topbar) {
    animation: none;
  }

  .emerge-animation.picture-entry:not(.arrived-by-paging) {
    animation-name: emerge-picture;
    animation-delay: 0ms;
  }

  @media (prefers-reduced-motion: reduce) {
    .emerge-animation {
      animation: none;
    }
  }

  .note-detail-keyboard-surface {
    box-sizing: border-box;
    height: var(--app-usable-viewport-height, 100dvh);
    padding-bottom: max(
      var(--app-safe-area-bottom),
      var(--app-keyboard-overlap-height, env(keyboard-inset-height, 0px)),
      var(--note-panel-height, 0px)
    );
  }
</style>
