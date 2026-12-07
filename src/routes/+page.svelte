<script lang="ts">
  import { onMount, tick } from "svelte";
  import { page } from "$app/state";
  import type { Attachment } from "svelte/attachments";
  import {
    afterNavigate,
    disableScrollHandling,
    invalidateAll,
    onNavigate,
  } from "$app/navigation";
  import { ingestPaths, trashMemories } from "$lib/commands";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { notice } from "$runes";
  import type { LinkMemory } from "$lib/types/links";
  import { installLibraryLinkPaste } from "$lib/utils/libraryLinkPaste";
  import {
    Icon,
    MemoryTile,
    PinnedStrip,
    QuickMenu,
    RefreshSkeleton,
  } from "$components";
  import { lift, liftScope } from "$lib/components/Field";
  import { FirstRunField, FirstRunStage } from "$lib/components/FirstRun";
  import Shell from "$lib/components/Shell/Shell.svelte";
  import type { ShellContext } from "$lib/components/Shell/types";
  import { refresh } from "$icons";
  import {
    NO_RESULTS,
    SEMANTIC_PENDING,
    observeFileDrag,
    registerFileDropHandler,
    withPublishedRows,
  } from "$lib/utils";
  import { pullStretch } from "$lib/attachments";
  import {
    clearDashboardRestoreSnapshot,
    readDashboardRestoreSnapshot,
    writeDashboardRestoreSnapshot,
    type DashboardRestoreSnapshot,
  } from "$lib/utils/dashboardRestore";
  import {
    memoryGridClass,
    memoryPageClass,
    MemoryGrid,
    setMemoryGrid,
  } from "$lib/runes/memoryGrid.svelte";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { holdEmptyResults } from "$lib/runes/heldResults.svelte";
  import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
  import { search } from "$lib/components/Shell/search.svelte";
  import { dashboardMemories } from "$lib/utils/dashboardMemories";
  import { blocksKey } from "$lib/search/blocks";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { VirtualMasonry } from "$lib/runes/virtualMasonry.svelte";
  import {
    virtualEntryOf,
    virtualEntryOfIndexRow,
  } from "$lib/utils/virtualEntry";
  import { library } from "$lib/library/library.svelte";
  import type { MemoryIndexRow } from "$lib/db";
  import type { Memory } from "$types";
  import type { PageProps } from "./$types";

  const DASHBOARD_RESTORE_MAX_MS = 900;
  const DASHBOARD_RESTORE_TOLERANCE = 16;
  const DASHBOARD_RESTORE_MAX_ANCHOR_DELTA = 1600;

  let { data }: PageProps = $props();

  const prefersReducedMotion =
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  const grid = new MemoryGrid();
  setMemoryGrid(grid);
  grid.listContext = () => ({
    source: "dashboard",
    url: window.location.pathname + window.location.search,
    ids: memories.map(memory => memory.id),
  });

  const libraryContext: ShellContext = { kind: "library" };
  const isPhone = $derived(formFactor.compact);

  let firstRunField: ReturnType<typeof FirstRunField> | undefined = $state();
  let composerGrid: HTMLDivElement | null = $state(null);
  let isDragActive = $state(false);
  let isUploading = $state(false);

  const PULL_THRESHOLD = 90;
  const MAX_PULL = 90;
  const REFRESH_MIN_MS = 500;
  const AXIS_LOCK_PX = 8;
  let pullStartX = 0;
  let pullStartY = $state(0);
  let pullAxisLocked = false;
  let pullDelta = $state(0);
  let isPulling = $state(false);
  let isRefreshing = $state(false);

  let restoreRafId: number | null = null;
  let restoreRunToken = 0;

  const fromLibrary = $derived(data.memories === null);
  const loadedMemories = $derived(
    data.memories
      ? withPublishedRows(data.memories, data.memoriesLoadedAt)
      : [],
  );
  const memoryById = $derived(
    new Map(loadedMemories.map(memory => [memory.id, memory])),
  );
  // A search lists its result ids, laid out from the library index, and
  // brings cards for the first ones; a Space without a query lists its
  // member cards.
  const listed = $derived.by<(MemoryIndexRow | Memory)[]>(() => {
    if (!data.memoryIds) return loadedMemories;
    const rows: (MemoryIndexRow | Memory)[] = [];
    for (const id of data.memoryIds) {
      const row = library.row(id) ?? memoryById.get(id);
      if (row) rows.push(row);
    }
    return rows;
  });
  const held = holdEmptyResults(
    () => listed,
    () => blocksKey(data.searchBlocks),
    () => search.typedKey,
  );
  const memories = $derived(
    dashboardMemories<MemoryIndexRow | Memory>(
      fromLibrary ? library.index : held.rows,
      data.dashboardHiddenMemoryIds,
      data.searchBlocks.length > 0,
      data.memoryScopeId,
    ),
  );

  function cardFor(id: string): Memory | undefined {
    return fromLibrary
      ? library.card(id)
      : (memoryById.get(id) ?? library.card(id));
  }

  function restoredScroll(grid: VirtualMasonry): number | null {
    const snapshot = readDashboardRestoreSnapshot();
    if (
      !snapshot ||
      snapshot.path !== window.location.pathname ||
      snapshot.search !== window.location.search
    ) {
      return null;
    }
    const top = grid.topOf(snapshot.memoryId);
    if (top === null || snapshot.cardViewportTop === null) {
      return snapshot.scrollY;
    }
    return top - snapshot.cardViewportTop;
  }

  const pinnedIds = $derived(
    memories.filter(memory => memory.is_pinned).map(memory => memory.id),
  );
  const pinnedMemories = $derived(
    pinnedIds.map(cardFor).filter(memory => memory !== undefined),
  );

  const virtual = new VirtualMasonry(
    () =>
      memories.map(row =>
        "attachment_count" in row
          ? virtualEntryOfIndexRow(row)
          : virtualEntryOf(row),
      ),
    restoredScroll,
  );
  grid.virtual = virtual;
  const arrivalEndsAt = performance.now() + 700;

  $effect(() => {
    const shown = [...pinnedIds, ...virtual.upcoming];
    if (fromLibrary) library.want("dashboard", shown);
    else
      library.want(
        "dashboard",
        shown.filter(id => !memoryById.has(id)),
      );
  });
  $effect(() => () => library.release("dashboard"));

  const searching = $derived(data.searchBlocks.length > 0);
  const firstRun = $derived(memories.length === 0 && !searching);

  onNavigate(navigation => {
    const { type, to, complete } = navigation;
    const target = "event" in navigation ? navigation.event.target : null;
    if (
      type !== "link" ||
      !(target instanceof Element) ||
      !target.closest(".memory-card a, .pinned-tile") ||
      to?.route.id !== "/[id]" ||
      !searching ||
      search.fieldKey !== blocksKey(data.searchBlocks) ||
      !memories.some(memory => memory.id === to.params?.id)
    )
      return;
    void search.rememberAfterOpening(search.text, to.url.href, complete);
  });

  // Damped finger travel — eases toward MAX_PULL for a rubber-band feel.
  const pullOffset = $derived(
    isRefreshing ? 0 : MAX_PULL * (1 - Math.exp(-pullDelta / MAX_PULL)),
  );
  const pullProgress = $derived(Math.min(pullOffset / PULL_THRESHOLD, 1));
  const stretchProgress = $derived(prefersReducedMotion ? 0 : pullProgress);

  // The hint icon is the lead element — it travels furthest, capped at ICON_TRAVEL.
  const ICON_TRAVEL = 64;
  const iconTravel = $derived(
    prefersReducedMotion ? 0 : pullProgress * ICON_TRAVEL,
  );
  const iconRotate = $derived(prefersReducedMotion ? 0 : pullProgress * 270);

  // Heights of the real cards, captured just before a refresh so the skeleton
  // can fill the exact slots they occupied.
  let skeletonCards = $state<number[]>([]);

  function handleTouchStart(e: TouchEvent) {
    if (window.scrollY > 0 || grid.menu || e.touches.length > 1) return;
    pullStartX = e.touches[0].clientX;
    pullStartY = e.touches[0].clientY;
    pullAxisLocked = false;
    isPulling = true;
    pullDelta = 0;
  }

  function handleTouchMove(e: TouchEvent) {
    if (!isPulling) return;
    const deltaX = e.touches[0].clientX - pullStartX;
    const delta = e.touches[0].clientY - pullStartY;
    if (!pullAxisLocked && Math.hypot(deltaX, delta) > AXIS_LOCK_PX) {
      pullAxisLocked = true;
      if (Math.abs(deltaX) > Math.abs(delta)) {
        isPulling = false;
        pullDelta = 0;
        return;
      }
    }
    pullDelta = Math.max(0, delta);
    // Suppress native overscroll so the page reads as being stretched.
    if (pullDelta > 0 && window.scrollY <= 0) e.preventDefault();
  }

  function handleTouchEnd() {
    if (!isPulling) return;
    const triggered = pullDelta >= PULL_THRESHOLD;
    isPulling = false;
    pullDelta = 0;
    if (triggered) triggerRefresh();
  }

  // touchmove must be non-passive for preventDefault to take effect.
  const pullTouch: Attachment<HTMLElement> = node => {
    node.addEventListener("touchmove", handleTouchMove, { passive: false });
    return () => node.removeEventListener("touchmove", handleTouchMove);
  };

  function captureSkeletonLayout() {
    if (typeof document === "undefined") return;
    const cards = document.querySelectorAll<HTMLElement>(".memory-card");
    skeletonCards = Array.from(cards, card => card.offsetHeight);
  }

  async function triggerRefresh() {
    captureSkeletonLayout();
    isRefreshing = true;
    try {
      await Promise.all([
        invalidateAll(),
        new Promise(resolve => setTimeout(resolve, REFRESH_MIN_MS)),
      ]);
    } finally {
      isRefreshing = false;
    }
  }

  function wantedViewportTop(
    snapshot: DashboardRestoreSnapshot,
    rect: DOMRect,
  ): number {
    if (snapshot.cardViewportTop !== null) return snapshot.cardViewportTop;
    const fullyVisible = rect.top >= 0 && rect.bottom <= window.innerHeight;
    return fullyVisible ? rect.top : (window.innerHeight - rect.height) / 2;
  }

  function clampScrollY(value: number): number {
    const maxScrollY = Math.max(
      0,
      document.documentElement.scrollHeight - window.innerHeight,
    );

    return Math.min(Math.max(0, value), maxScrollY);
  }

  function findDashboardCard(
    snapshot: DashboardRestoreSnapshot,
  ): HTMLElement | null {
    const cards = Array.from(
      document.querySelectorAll<HTMLElement>(".memory-card[data-memory-id]"),
    );

    return (
      cards.find(card => card.dataset.memoryId === snapshot.memoryId) ??
      cards.find(
        card => card.dataset.memoryIndex === String(snapshot.memoryIndex),
      ) ??
      null
    );
  }

  function captureDashboardRestoreSnapshot(
    memoryId: string,
    memoryIndex: number,
    event: MouseEvent,
  ) {
    if (grid.selection.active || typeof window === "undefined") return;
    if (event.defaultPrevented) return;
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
      return;
    }

    const card = event.currentTarget;
    if (!(card instanceof HTMLElement)) return;

    const rect = card.getBoundingClientRect();

    const snapshot: DashboardRestoreSnapshot = {
      path: window.location.pathname,
      search: window.location.search,
      scrollY: window.scrollY,
      memoryId,
      memoryIndex,
      cardViewportTop: rect.top,
      timestamp: Date.now(),
    };

    writeDashboardRestoreSnapshot(snapshot);
  }

  async function restoreDashboardFromSnapshot(token: number) {
    const restoreSnapshot = readDashboardRestoreSnapshot();
    if (!restoreSnapshot) return;

    if (
      restoreSnapshot.path !== window.location.pathname ||
      restoreSnapshot.search !== window.location.search
    ) {
      return;
    }

    const snapshot = restoreSnapshot;

    await tick();

    const startedAt = performance.now();
    let anchorSeen = false;
    let fallbackApplied = false;

    function finish() {
      if (restoreRafId !== null) {
        cancelAnimationFrame(restoreRafId);
        restoreRafId = null;
      }

      clearDashboardRestoreSnapshot();
    }

    function frame() {
      restoreRafId = null;

      if (token !== restoreRunToken) return;

      const targetCard = findDashboardCard(snapshot);

      if (targetCard) {
        const rect = targetCard.getBoundingClientRect();

        if (rect.height > 0) {
          anchorSeen = true;

          const desiredScrollY = clampScrollY(
            window.scrollY + rect.top - wantedViewportTop(snapshot, rect),
          );

          const anchorDelta = Math.abs(desiredScrollY - snapshot.scrollY);

          if (
            snapshot.cardViewportTop === null ||
            anchorDelta <= DASHBOARD_RESTORE_MAX_ANCHOR_DELTA
          ) {
            if (Math.abs(window.scrollY - desiredScrollY) > 2) {
              window.scrollTo({ top: desiredScrollY, behavior: "auto" });
            }

            const adjustedRect = targetCard.getBoundingClientRect();

            if (
              Math.abs(
                adjustedRect.top - wantedViewportTop(snapshot, adjustedRect),
              ) <= DASHBOARD_RESTORE_TOLERANCE
            ) {
              finish();
              return;
            }
          } else if (!fallbackApplied) {
            fallbackApplied = true;
            window.scrollTo({
              top: clampScrollY(snapshot.scrollY),
              behavior: "auto",
            });
          }
        }
      }

      const heightReady =
        document.documentElement.scrollHeight >=
        snapshot.scrollY + window.innerHeight;

      if (!anchorSeen && heightReady && !fallbackApplied) {
        fallbackApplied = true;
        window.scrollTo({
          top: clampScrollY(snapshot.scrollY),
          behavior: "auto",
        });
      }

      if (performance.now() - startedAt >= DASHBOARD_RESTORE_MAX_MS) {
        if (!fallbackApplied) {
          window.scrollTo({
            top: clampScrollY(snapshot.scrollY),
            behavior: "auto",
          });
        }

        finish();
        return;
      }

      restoreRafId = requestAnimationFrame(frame);
    }

    if (restoreRafId !== null) {
      cancelAnimationFrame(restoreRafId);
    }

    restoreRafId = requestAnimationFrame(frame);
  }

  function scheduleDashboardRestore(): boolean {
    const snapshot = readDashboardRestoreSnapshot();
    if (!snapshot) return false;

    if (
      snapshot.path !== window.location.pathname ||
      snapshot.search !== window.location.search
    ) {
      return false;
    }

    restoreRunToken += 1;
    void restoreDashboardFromSnapshot(restoreRunToken);
    return true;
  }

  onMount(() => {
    if (scheduleDashboardRestore()) disableScrollHandling();
    const stopLinkPaste = installLibraryLinkPaste({
      spaceId: () => data.memoryScopeId ?? undefined,
      onSaved: handleSavedLink,
      onError: (error, retry) => {
        void logError(`Library link creation failed: ${String(error)}`);
        notice.error("Couldn't save the link", String(error), {
          label: "Retry",
          run: retry,
        });
      },
    });
    const unregisterFileDrop = registerFileDropHandler({
      onHover: active => (isDragActive = active),
      onDrop: (paths, point) => {
        firstRunField?.noteDrop(point);
        void handleDroppedPaths(paths);
      },
    });

    const stopObservingDrag = observeFileDrag(
      active => (isDragActive = active),
    );

    return () => {
      stopLinkPaste();
      stopObservingDrag();
      unregisterFileDrop();
      if (restoreRafId !== null) {
        cancelAnimationFrame(restoreRafId);
      }
    };
  });

  afterNavigate(navigation => {
    if (navigation.to?.url.pathname !== "/") return;

    const snapshot = readDashboardRestoreSnapshot();
    if (!snapshot) return;

    if (
      snapshot.path !== window.location.pathname ||
      snapshot.search !== window.location.search
    ) {
      return;
    }

    scheduleDashboardRestore();
  });

  async function handleDroppedPaths(paths: string[]) {
    isUploading = true;
    try {
      await ingestPaths({ paths, createMemory: true });
    } finally {
      isUploading = false;
    }
  }

  async function handleSavedLink(link: LinkMemory) {
    try {
      await invalidateAll();
      if (fromLibrary) await library.revalidate();
      await tick();
      if (memories.some(memory => memory.id === link.memoryId)) {
        notice.silent("Link saved");
      } else {
        notice.undo(
          "Link saved",
          async () => {
            await trashMemories([link.memoryId]);
            await invalidateAll();
          },
          "It is outside this search.",
        );
      }
    } catch (error) {
      void logError(
        `Saved link could not refresh the library: ${String(error)}`,
      );
      notice.error("Link saved; library couldn't refresh", String(error), {
        label: "Retry",
        run: invalidateAll,
      });
    }
  }

  useLayer(
    "select",
    () => grid.selection.active,
    () => grid.selection.clear(),
  );
</script>

<div
  class={[
    memoryPageClass(isPhone),
    "min-h-dvh bg-[#07090d]",
    isDragActive && "rounded-3xl ring-1 ring-white/10 ring-inset",
  ]}
  role="region"
  aria-label="Memories"
  ontouchstart={handleTouchStart}
  ontouchend={handleTouchEnd}
  ontouchcancel={handleTouchEnd}
  {@attach pullTouch}
>
  {#if isPulling || isRefreshing}
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-x-0 top-3 z-20 flex justify-center"
    >
      <div
        class={[
          "flex size-8 items-center justify-center rounded-full border border-white/10 bg-white/5 backdrop-blur-sm",
          isRefreshing && "animate-spin",
        ]}
        style={isRefreshing
          ? ""
          : `transform: translateY(${iconTravel}px) rotate(${iconRotate}deg); opacity: ${pullProgress}; transition: ${
              isPulling ? "none" : "transform 320ms cubic-bezier(0.22,1,0.36,1)"
            };`}
      >
        <Icon icon={refresh} class="size-4 text-(--nk-amber)" />
      </div>
    </div>
  {/if}

  {#if data.memoryDatabaseError || data.spacesDatabaseError || (fromLibrary && library.error)}
    <div
      class="mb-3 rounded-2xl border border-(--nk-amber)/15 bg-(--nk-amber)/8 px-4 py-3 text-sm text-(--nk-amber)/70"
      role="status"
    >
      Your memories can't load right now. They're still on your device and will
      reappear once the database opens.
    </div>
  {/if}

  <FirstRunField
    bind:this={firstRunField}
    {memories}
    {searching}
    light={isDragActive ? 1 : 0}
  />

  <div {@attach pullStretch(() => stretchProgress)}>
    <PinnedStrip memories={pinnedMemories} />

    {#if !searching}
      <FirstRunStage centered={firstRun} target={composerGrid} />
    {/if}

    <div
      bind:this={composerGrid}
      class={memoryGridClass(memoryLayout.current)}
      {@attach liftScope}
      {@attach grid.observe}
      {@attach virtual.observe}
      {@attach pullStretch(() => stretchProgress)}
    >
      {#if isRefreshing}
        <RefreshSkeleton cards={skeletonCards} place={virtual.extra} />
      {:else if grid.ready}
        {#each virtual.visible as tile (tile.id)}
          {@const memory = cardFor(tile.id)}
          {#if memory}
            <MemoryTile
              {memory}
              index={tile.index}
              placement={tile}
              {virtual}
              arrives={performance.now() < arrivalEndsAt}
              onOpen={event =>
                captureDashboardRestoreSnapshot(memory.id, tile.index, event)}
            />
          {/if}
        {/each}
        {#if memories.length === 0}
          {#if searching}
            <div
              class="col-span-full flex flex-col items-center justify-center py-16 text-center"
              data-masonry-columns="all"
              {@attach virtual.extra}
            >
              {#if data.semanticPending}
                <p class="font-serif text-white/50" role="status">
                  {SEMANTIC_PENDING}
                </p>
              {:else}
                <p class="font-serif text-white/50">{NO_RESULTS.title}</p>
                <p class="mt-1.5 text-sm text-white/50">{NO_RESULTS.hint}</p>
              {/if}
            </div>
          {/if}
        {/if}
      {/if}
    </div>
  </div>

  {#if isUploading}
    <div
      class="pointer-events-none fixed inset-0 z-40 flex items-center justify-center bg-zinc-950/70 backdrop-blur-sm"
    >
      <div
        class="flex flex-col items-center gap-3"
        style="animation: synapse-fire 600ms ease-out both;"
      >
        <div
          class="pulse-orb size-10 rounded-full border border-white/10 bg-white/5"
          style="--pulse-dur: 1.5s;"
        ></div>
        <span class="text-sm text-white/50">Saving…</span>
      </div>
    </div>
  {/if}
  <QuickMenu {grid} />
</div>

<Shell context={libraryContext} spaces={data.spaces} />
