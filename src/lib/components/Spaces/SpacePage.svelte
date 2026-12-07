<script lang="ts">
  import AutomaticSpaceLabel from "$lib/components/Spaces/AutomaticSpaceLabel.svelte";
  import { page } from "$app/state";
  import QueryEditor from "$lib/components/Spaces/QueryEditor.svelte";
  import SceneTiles from "$lib/components/Spaces/SceneTiles.svelte";
  import SpacePanel from "$lib/components/Spaces/SpacePanel.svelte";
  import SpaceScene from "$lib/components/Spaces/SpaceScene.svelte";
  import QueryTokens from "$lib/components/Shell/QueryTokens.svelte";
  import { icons } from "$lib/components/Note/dock/icons";
  import { savedSpaceQuery } from "$lib/spaces/query";
  import { onMount, onDestroy, tick, untrack, type Snippet } from "svelte";
  import { goto, invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { lock, trash } from "$icons";
  import { Icon, MemoryTile, QuickMenu } from "$components";
  import { VirtualMasonry } from "$lib/runes/virtualMasonry.svelte";
  import { virtualEntryOf } from "$lib/utils/virtualEntry";
  import { Field, type Rect } from "$lib/components/Field";
  import { isFieldEligible } from "$lib/components/Field/choose";
  import Shell from "$lib/components/Shell/Shell.svelte";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import {
    memoryGridClass,
    memoryPageClass,
    MemoryGrid,
    setMemoryGrid,
  } from "$lib/runes/memoryGrid.svelte";
  import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { sessionRelockSpace } from "$lib/commands";
  import { withPublishedRows } from "$lib/utils";
  import { registerFileDropHandler } from "$lib/utils/fileDrop";
  import {
    getSpaceImageUrl,
    getSpaceLabel,
    spaceGlyph,
  } from "$lib/utils/spaces";
  import { spaceBackdrop, type SpaceBackdrop } from "$lib/spaces/backdrops";
  import { CARD_FIELD_REST_FPS } from "$lib/spaces/scene";
  import { sessionSpaces, sessionSpaceMemoryIds, spaceSettings } from "$runes";
  import type { Space, SpaceDetail, ProtectedSpaceView } from "$lib/types";
  import { createVaultSearch } from "$lib/memoryStore/vaultSearch.svelte";
  import { takeVaultSearch } from "$lib/memoryStore/vaultSearchHandoff";
  import {
    createVaultSpaceStore,
    vaultSpaceDetail,
    vaultTagPool,
  } from "$lib/memoryStore/vaultSpace";
  import { spaceStore, setSpaceStore } from "$lib/memoryStore/spaceStore";
  import { memoryOfProtectedCard } from "$lib/utils/protectedMemory";
  import { PROTECTED_GRID_ATTRIBUTE } from "$lib/utils/protectedMedia";
  import { setProtectedScope } from "$lib/runes/protectedScope";
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import { createProtectedNote } from "$lib/memoryStore/protectedCreate";
  import { hasUnsaved, saveHeldEdits } from "$lib/memoryStore/protectedRescue";
  import { vaultFieldMemories } from "$lib/utils/vaultField";
  import { notice } from "$lib/runes/activity.svelte";
  import { flushProtectedEdits } from "$lib/utils/protectedFlush";
  import { SearchModel } from "$lib/components/Shell/search.svelte";
  import { captureHost } from "$lib/components/Shell/captureState.svelte";
  import type { CaptureId } from "$lib/components/Shell/types";
  import ProtectedComposer from "$lib/components/Protected/ProtectedComposer.svelte";
  import ProtectedAutomaticBanner from "$lib/components/Protected/ProtectedAutomaticBanner.svelte";
  import RestoringBanner from "$lib/components/Protected/RestoringBanner.svelte";
  import { trashCopy } from "$lib/trash/copy";

  const COVER_CHOICES = 5;
  const PHONE_FIELD_DIM = 0.33;
  const FIELD_FILL = 14;
  const QUIET_SELECTORS = "[data-titlebar] > *, [data-dock]";
  const NAME_FORM = "space-name-form";

  type PlainData = {
    space: SpaceDetail;
    spaces: Space[];
    allTags: string[];
    loadedAt: number;
  };

  let {
    data,
    vault,
    nameEditor,
  }: {
    data?: PlainData;
    vault?: ProtectedSpaceView;
    nameEditor?: Snippet<[string, () => Promise<void>]>;
  } = $props();
  const initialVault = untrack(() => vault);
  const store = initialVault
    ? createVaultSpaceStore(initialVault.id, initialVault.epoch)
    : spaceStore();
  setSpaceStore(store);

  const vaultSearch = initialVault
    ? createVaultSearch(takeVaultSearch(initialVault.id, initialVault.epoch))
    : undefined;
  const searchModel = initialVault
    ? new SearchModel(
        true,
        prefix => (vault ? vaultTagPool(vault, prefix) : []),
        true,
      )
    : undefined;
  if (searchModel && vaultSearch) searchModel.text = vaultSearch.query;
  onDestroy(() => vaultSearch?.destroy());

  if (initialVault)
    setProtectedScope({ spaceId: initialVault.id, epoch: initialVault.epoch });

  $effect(() => {
    const revision = vault;
    if (revision) untrack(() => vaultSearch?.showContentsOf(revision));
  });

  $effect(() => {
    if (vaultSearch && searchModel) vaultSearch.query = searchModel.text;
  });

  $effect(() => {
    if (!vault || queryEditing) return;
    return captureHost.aimAtVault({ spaceId: vault.id, epoch: vault.epoch });
  });

  $effect(() => {
    if (!vault) return;
    const { id, epoch } = vault;
    const cover = protectedFilePick.take(
      id,
      epoch,
      undefined,
      undefined,
      "cover",
    )?.[0];
    if (cover) {
      panelOpen = true;
      void store
        .patchProfile(id, { cover })
        .then(() => store.refreshProfile())
        .catch(() => notice.error("Couldn't add the cover"));
    }
    const files = protectedFilePick.take(id, epoch);
    if (files)
      void store
        .importFiles(id, { files })
        .catch(() => notice.error("Couldn't add to the protected space"));
  });

  $effect(() => {
    if (!vault || !hasUnsaved(vault.id)) return;
    void saveHeldEdits(vault.id, vault.epoch).then(({ saved, refused }) => {
      if (refused > 0)
        notice.error(
          "Some changes made before the space locked weren't saved",
          "The memory changed on another device. They stay in memory until you close the app.",
        );
      if (saved > 0) {
        notice.silent("Saved the changes made before the space locked");
        void invalidate("vault:space");
      }
    });
  });

  let composing = $state(false);

  async function startVaultCapture(id: CaptureId) {
    const target = vault;
    if (!target || !sessionSpaces.has(target.id)) return;
    if (id === "link") composing = true;
    else if (id === "note") {
      try {
        const memoryId = await createProtectedNote(target.id, target.epoch);
        if (sessionSpaces.has(target.id))
          await goto(`/vault/${target.id}/${memoryId}`);
      } catch {
        notice.error("Couldn't start a note");
      }
    } else captureHost.start(id);
  }

  const compact = $derived(formFactor.compact);
  const grid = new MemoryGrid();
  setMemoryGrid(grid);
  grid.listContext = () => ({
    source: vault ? "vault" : "space",
    url: window.location.pathname,
    ids: memories.map(memory => memory.id),
  });

  let panelOpen = $state(false);
  let dropGrid = $state<HTMLElement>();
  let dropHover = $state(false);
  let header = $state<HTMLElement>();
  let panelButton = $state<HTMLButtonElement>();
  let sceneFailure = $state("");

  const space = $derived(vault ? vaultSpaceDetail(vault) : data!.space);
  const href = $derived(vault ? `/vault/${vault.id}` : `/spaces/${space.slug}`);
  const coverUrl = $derived(vault ? getSpaceImageUrl(space) : null);
  const visibleCards = $derived(vaultSearch?.hits ?? vault?.memories);
  const cardById = $derived(
    new Map(visibleCards?.map(card => [card.id, card])),
  );
  const query = $derived(savedSpaceQuery(space.query_string));
  const fresh = $derived(!vault && page.url.searchParams.get("new") === "1");
  const queryEditing = $derived(
    page.url.searchParams.get("edit") === "search" && !!query,
  );
  const memories = $derived(
    visibleCards
      ? visibleCards.map(memoryOfProtectedCard)
      : withPublishedRows(space.memories, data!.loadedAt),
  );
  const memoryById = $derived(
    new Map(memories.map(memory => [memory.id, memory])),
  );
  const virtual = new VirtualMasonry(() => memories.map(virtualEntryOf));
  grid.virtual = virtual;
  const arrivalEndsAt = performance.now() + 700;
  const fieldMemories = $derived(
    vault ? vaultFieldMemories(vault.memories) : space.memories,
  );
  const count = $derived(space.memories.length);
  const backdrop = $derived(spaceBackdrop(space.backdrop));
  const steppedBack = $derived(panelOpen || fresh);
  $effect(() => {
    const target = dropGrid;
    if (!target || steppedBack || composing || !store.allows("spaceImports"))
      return;
    const unregister = registerFileDropHandler({
      target: () => target,
      onHover: active => (dropHover = active),
      onDrop(paths) {
        void store
          .importFiles(space.id, { paths })
          .catch(() => notice.error("Couldn't add files to this space"));
      },
    });
    return () => {
      unregister();
      dropHover = false;
    };
  });
  const surge = $derived(`${steppedBack}:${count}`);

  const photoAttachments = $derived(
    vault
      ? [
          ...new Set(
            [
              vault.image_media_id,
              ...vault.memories
                .filter(card => card.type === "image" && !card.media_unreadable)
                .map(
                  card =>
                    card.attachments.find(file =>
                      file.mime_type.startsWith("image/"),
                    )?.id,
                ),
            ].filter((id): id is string => !!id),
          ),
        ]
      : [
          ...new Set(
            space.memories
              .filter(
                memory => memory.type === "image" && isFieldEligible(memory),
              )
              .map(memory => memory.attachments?.[0]?.id)
              .filter((id): id is string => !!id),
          ),
        ],
  );
  const coverChoices = $derived(photoAttachments.slice(0, COVER_CHOICES));

  function quietZones(): Rect[] {
    const elements = [
      ...(header?.children ?? []),
      ...document.querySelectorAll(QUIET_SELECTORS),
    ];
    return elements.map(element => {
      const box = element.getBoundingClientRect();
      return { x: box.x, y: box.y, w: box.width, h: box.height };
    });
  }

  async function togglePanel() {
    if (panelOpen) return closePanel();
    panelOpen = true;
    await tick();
  }

  async function closePanel() {
    if (!panelOpen) return;
    panelOpen = false;
    await tick();
    panelButton?.focus({ preventScroll: true });
  }

  async function pickLandingScene(next: SpaceBackdrop) {
    if (store.sealed) return;
    sceneFailure = "";
    try {
      await store.setBackdrop(space.id, next);
      await invalidate("space:detail");
    } catch (error) {
      void logError(`Couldn't set the scene of [${space.id}]: ${error}`);
      sceneFailure = "Couldn't change the scene. Try again.";
    }
  }

  async function finishLanding() {
    const url = new URL(page.url.href);
    url.searchParams.delete("new");
    await goto(url, { replaceState: true, reset: false });
    await invalidate("space:detail");
    await tick();
    panelButton?.focus({ preventScroll: true });
  }

  async function relock() {
    if (!vault) return;
    const { id } = vault;
    await flushProtectedEdits([id]);
    sessionSpaces.delete(id);
    sessionSpaceMemoryIds.delete(id);
    await sessionRelockSpace(id, { alreadyFlushed: true });
    await invalidate("spaces:list");
    await goto("/");
  }

  $effect(() => {
    if (!spaceSettings.showSettings) return;
    spaceSettings.showSettings = false;
    if (!fresh && store.allows("spaceSettings")) void togglePanel();
  });

  $effect(() => {
    if (!vault) return;
    sessionSpaceMemoryIds.set(space.id, new Set(space.memories.map(m => m.id)));
  });

  onMount(() => () => {
    spaceSettings.showSettings = false;
  });

  useLayer(
    "select",
    () => grid.selection.active,
    () => grid.selection.clear(),
  );
</script>

<div
  class="space-page"
  data-stepped={steppedBack}
  data-panel={panelOpen}
  data-compact={compact}
>
  <div class="bg" aria-hidden="true" data-backdrop={backdrop}>
    {#if backdrop === "field"}
      <Field
        memories={fieldMemories}
        composition="space-depth"
        fill={FIELD_FILL}
        veiled
        restFps={CARD_FIELD_REST_FPS}
        far={compact}
        dim={compact && !steppedBack ? PHONE_FIELD_DIM : 0}
        clear={quietZones}
        {surge}
      />
    {:else}
      {#key backdrop}<SpaceScene
          scene={backdrop}
          remember={!store.sealed}
        />{/key}
      <div class="band"></div>
    {/if}
  </div>

  {#if queryEditing}
    {#key space.id}<QueryEditor
        {space}
        {href}
        privatePool={searchModel
          ? prefix => (vault ? vaultTagPool(vault, prefix) : [])
          : undefined}
      />{/key}
  {:else}
    <section class={[memoryPageClass(compact), "rise", "page"]}>
      <header bind:this={header} class="head">
        <div class="glyph" aria-hidden="true">
          {#if coverUrl}
            <img
              src={coverUrl}
              alt=""
              data-protected-media
              class="size-full rounded-[inherit] object-cover"
            />
          {:else}
            <span class="leading-none">{spaceGlyph(space)}</span>
          {/if}
        </div>
        <div class="min-w-0 flex-1">
          {#if fresh && nameEditor}
            {@render nameEditor(NAME_FORM, finishLanding)}
          {:else}
            <h1 class="title nk-title truncate text-[1.9rem]">
              {getSpaceLabel(space)}
            </h1>{/if}
          {#if space.is_automatic}<AutomaticSpaceLabel />{/if}
          <p class="nk-meta mt-0.5">
            {count}
            {count === 1 ? "memory" : "memories"}
          </p>
        </div>
        {#if vault}
          <a
            href={`${href}/trash`}
            class="control relative"
            aria-label={trashCopy.vault.spaceLinkAria(vault.trashed_count)}
            data-testid="vault-trash-link"
          >
            <Icon icon={trash} class="size-4" />
            {#if vault.trashed_count}<span
                class="absolute -top-1 -right-1 text-xs"
                >{vault.trashed_count}</span
              >{/if}
          </a>
          <button
            type="button"
            class="control"
            onclick={relock}
            aria-label="Lock space"
          >
            <Icon icon={lock} class="size-4" />
          </button>
        {/if}
        {#if fresh}
          <button type="submit" form={NAME_FORM} class="done">Done</button>
        {:else if store.allows("spaceSettings")}
          <button
            bind:this={panelButton}
            type="button"
            class="control panel-button"
            class:open={panelOpen}
            aria-label="Space panel"
            aria-pressed={panelOpen}
            aria-controls="space-panel"
            onclick={togglePanel}>{@html icons.panelRight}</button
          >
        {/if}
      </header>
      {#if !vault}<RestoringBanner spaceId={space.id} />{/if}

      {#if fresh}
        <div class="picker">
          <p class="nk-meta" id="landing-scene-label">
            Scene behind this space
          </p>
          <SceneTiles
            value={backdrop}
            onchange={pickLandingScene}
            columns={6}
          />
          {#if sceneFailure}<p class="nk-meta text-red-300" role="alert">
              {sceneFailure}
            </p>{/if}
        </div>
      {:else if query}
        <div class="query-summary">
          <span class="nk-meta">From</span><QueryTokens
            scope={space}
            value={query.blocks}
            readonly
            pinned={query.pinned_dates}
          /><a class="nk-action" href="{href}?edit=search">Edit search</a>
        </div>
      {/if}
      {#if vault}
        <ProtectedAutomaticBanner
          spaceId={vault.id}
          epoch={vault.epoch}
          revision={vault}
        />
        {#if vault.unreadable_blobs}
          <p class="nk-meta" role="status">
            {vault.unreadable_blobs} stored items could not be read.
          </p>
        {/if}
      {/if}
      {#if vaultSearch?.ignoredFilters.length}
        <ul class="nk-meta" role="status">
          {#each vaultSearch.ignoredFilters as filter}
            <li>{filter.text} was not applied. {filter.reason}</li>
          {/each}
        </ul>
      {/if}
      <main
        bind:this={dropGrid}
        aria-label="Memories"
        class="cards"
        class:drop-hover={dropHover}
        inert={steppedBack}
      >
        {#if composing && vault}
          <ProtectedComposer
            spaceId={vault.id}
            epoch={vault.epoch}
            kinds={["link"]}
            onCreated={async () => {
              composing = false;
              if (searchModel) searchModel.text = "";
              await invalidate("vault:space");
            }}
            onCancel={() => (composing = false)}
          />
        {/if}
        {#if vaultSearch?.failed}
          <p class="nk-meta py-16 text-center" role="status">
            Search isn't available right now.
          </p>
        {:else if vaultSearch?.hits && memories.length === 0}
          <p class="nk-meta py-16 text-center" role="status">Nothing matches</p>
        {:else if memories.length === 0}
          <div class="flex flex-col items-center justify-center py-20">
            <div
              class="pulse-orb mb-4 size-14 rounded-full border border-white/4 bg-white/2"
            ></div>
            <p class="font-serif text-lg text-white/70">Empty space</p>
            <p class="mt-1 text-sm text-white/70">
              {space.is_automatic
                ? "Nothing matches yet. New memories that match will join."
                : "Memories you add will show up here."}
            </p>
          </div>
        {:else}
          <div
            class={memoryGridClass(memoryLayout.current)}
            data-testid={vault ? "vault-grid" : undefined}
            {...vault ? { [PROTECTED_GRID_ATTRIBUTE]: "" } : {}}
            {@attach grid.observe}
            {@attach virtual.observe}
          >
            {#if grid.ready}
              {#each virtual.visible as tile (tile.id)}
                {@const memory = memoryById.get(tile.id)}
                {@const card = cardById.get(tile.id)}
                {#if memory}
                  <MemoryTile
                    {memory}
                    index={tile.index}
                    placement={tile}
                    {virtual}
                    arrives={performance.now() < arrivalEndsAt}
                    href={vault ? `${href}/${memory.id}` : undefined}
                    preloadData={vault ? false : undefined}
                    locked={card?.media_unreadable}
                    badge={card?.has_conflict ? "Needs review" : undefined}
                  />
                {/if}
              {/each}
            {/if}
          </div>
        {/if}
      </main>
    </section>
  {/if}
</div>

{#if !fresh && !queryEditing && store.allows("spaceSettings")}
  <SpacePanel
    open={panelOpen}
    {space}
    allTags={data?.allTags ?? []}
    covers={coverChoices}
    onclose={closePanel}
  />
{/if}

{#if !queryEditing}
  <QuickMenu {grid} {space} />
  <Shell
    context={{ kind: "space", space }}
    spaces={data?.spaces ?? []}
    search={searchModel}
    capture={vault ? startVaultCapture : undefined}
  />
{/if}

<style>
  .query-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-bottom: 24px;
  }

  .query-summary :global(.tokens) {
    margin: 0;
    justify-content: flex-start;
  }

  .space-page {
    position: relative;
    min-height: 100dvh;
  }

  .bg {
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

  .rise {
    animation: soft-rise 320ms ease-out 100ms both;
  }

  .page {
    transition: padding-right 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 0 18px;
  }

  .title {
    text-shadow:
      0 0 14px rgb(9 9 11 / 0.9),
      0 0 3px rgb(9 9 11 / 0.8);
  }

  .glyph {
    display: grid;
    flex: none;
    place-items: center;
    width: 52px;
    height: 52px;
    font-size: 1.75rem;
    border-radius: 16px;
    background: rgb(255 255 255 / 0.08);
  }

  .control,
  .done {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    height: 44px;
    border-radius: 12px;
    color: rgb(255 255 255 / 0.7);
    cursor: pointer;
    outline: none;
    -webkit-tap-highlight-color: transparent;
  }

  .panel-button :global(svg) {
    width: 20px;
    height: 20px;
    pointer-events: none;
  }

  .panel-button.open {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .done {
    padding: 0 12px;
    color: var(--nk-cyan);
    font-size: 0.875rem;
    font-weight: 500;
  }

  .control:focus-visible,
  .done:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .control:hover {
      color: rgb(255 255 255 / 0.92);
    }
  }

  .picker {
    margin-bottom: 16px;
    padding: 12px;
    border-radius: 14px;
    background: rgb(9 9 11 / 0.78);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
  }

  .picker > .nk-meta:first-child {
    margin-bottom: 8px;
  }

  .cards {
    transition:
      opacity 260ms ease,
      transform 280ms cubic-bezier(0.2, 0.8, 0.3, 1);
  }

  .cards.drop-hover {
    border-radius: 24px;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.14) inset;
  }

  .space-page[data-stepped="true"] .cards {
    opacity: 0.06;
  }

  .cards :global(.memory-card .shell) {
    background: rgb(12 18 28);
    backdrop-filter: none !important;
  }

  @media (min-width: 900px) {
    .space-page[data-panel="true"] .page {
      padding-right: calc(var(--detail-panel-width, 400px) + 16px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .rise {
      animation: none;
    }

    .cards,
    .page {
      transition: none;
    }
  }
</style>
