<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { goto, invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { appStatus } from "$runes";
  import { createSpace, type Space } from "$lib/db";
  import { activity, notice } from "$lib/runes/activity.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
  import { SETTINGS_INDEX } from "$lib/settings/places";
  import type { StatusNeed } from "$lib/settings/needs";
  import { errorDetails } from "$lib/utils/errorDetails";
  import { MEMORY_LAYOUTS } from "$lib/utils/memoryLayout";
  import { getSpaceLabel } from "$lib/utils/spaces";
  import ActivityRow from "./ActivityRow.svelte";
  import {
    ACTIVITY_FILTERS,
    QUIET_LINES,
    buildRows,
    countEvents,
    filterEvents,
    mergeEvents,
    rowHeights,
    unseenErrorIds,
    type ActivityFilter,
  } from "./activityRows";
  import Glyph from "./Glyph.svelte";
  import { setDensity } from "./density.svelte";
  import LotusSection from "./LotusSection.svelte";
  import {
    LOTUS_METRICS,
    allocateSections,
    metricVars,
    panelBudget,
    sectionBodies,
    type SectionId,
    type SectionPlan,
  } from "./lotusLayout";
  import { motionMs } from "./motion";
  import { keepFocus } from "./focusKeeper";
  import { fixNeed } from "./openNeed";
  import NeedRow from "./NeedRow.svelte";
  import SpaceTiles from "./SpaceTiles.svelte";
  import {
    allRowVisible,
    matchSpaces,
    spaceItems,
    visibleSpaceCount,
  } from "./spaceRows";

  const CLOCK_MS = 30_000;
  const POPOVER_CAP = 820;
  const SETTLE_MS = 320;
  const ACTIVITY_FLOOR = 2;

  let {
    spaces,
    scope,
    sealed = false,
    surface,
    onGo,
    onClose,
  }: {
    spaces: Space[];
    sealed?: boolean;
    scope: Space | null;
    surface: "popover" | "sheet";
    onGo: (href: string) => void;
    onClose: () => void;
  } = $props();

  let root = $state<HTMLElement>();
  let probe = $state<HTMLElement>();
  let probeHeight = $state(0);
  let settled = $state(false);
  let extended = $state<SectionId | null>(null);
  let settling = $state<SectionId | null>(null);
  let filter = $state<ActivityFilter>("all");
  let query = $state("");
  let detailId = $state<string | null>(null);
  let now = $state(Date.now());
  let creating = $state(false);
  let settleTimer: ReturnType<typeof setTimeout> | undefined;

  const limit = $derived(
    probeHeight > 0 ? probeHeight - 1 : estimateLimit(surface),
  );
  const budget = $derived(panelBudget(limit));

  const needs = $derived(appStatus.needs);
  const events = $derived(
    mergeEvents(activity.history, activity.pendingErrors),
  );
  const counts = $derived(countEvents(events));
  const work = $derived(
    activity.work.filter(
      job =>
        !(job.kind === "models" && needs.some(need => need.id === "models")),
    ),
  );
  const rows = $derived(
    buildRows(filterEvents(events, filter), work, filter, now),
  );
  const matches = $derived(
    matchSpaces(spaces, query, space => getSpaceLabel(space)),
  );
  const showAllRow = $derived(query.trim() === "");

  const needItems = $derived(needs.map(() => LOTUS_METRICS.need));
  const activityItems = $derived(
    rows.length === 0 ? [LOTUS_METRICS.quiet] : rowHeights(rows, detailId),
  );
  const tileItems = $derived(
    matches.length === 0
      ? [LOTUS_METRICS.quiet]
      : spaceItems(matches.length, showAllRow),
  );

  const plans = $derived.by(() => {
    const list: SectionPlan[] = [];
    if (needs.length > 0)
      list.push({
        id: "needs",
        header: LOTUS_METRICS.header,
        items: needItems,
        floor: needItems.length,
        minimum: 1,
        lowest: 1,
        holdsFloor: true,
      });
    const hasRows = rows.length > 0;
    list.push({
      id: "activity",
      header: LOTUS_METRICS.header,
      items: activityItems,
      floor: ACTIVITY_FLOOR,
      minimum: hasRows ? 0 : 1,
      lowest: hasRows ? 0 : 1,
    });
    if (!sealed)
      list.push({
        id: "spaces",
        header: LOTUS_METRICS.header + LOTUS_METRICS.controls,
        items: tileItems,
        floor: 1,
        minimum: 1,
        lowest: matches.length > 0 ? 0 : 1,
      });
    return list;
  });

  const allocation = $derived(allocateSections(budget, plans));
  const bodies = $derived(sectionBodies(budget, plans, extended));
  const present = $derived(new Set(plans.map(plan => plan.id)));

  function rendersAll(id: SectionId): boolean {
    return extended === id || settling === id;
  }

  const shownNeeds = $derived(
    needs.slice(
      0,
      rendersAll("needs") ? needs.length : allocation.counts.needs,
    ),
  );
  const shownRows = $derived(
    rows.slice(
      0,
      rendersAll("activity") ? rows.length : allocation.counts.activity,
    ),
  );
  const shownSpaceItems = $derived(
    rendersAll("spaces") ? tileItems.length : allocation.counts.spaces,
  );
  const shownSpaces = $derived(
    matches.slice(0, visibleSpaceCount(shownSpaceItems, matches.length)),
  );

  useLayer(
    "menu",
    () => extended !== null,
    () => void collapse(),
  );

  $effect(() => {
    if (extended && !present.has(extended)) untrack(() => void collapse(false));
  });

  $effect(() => {
    const unseen = unseenErrorIds(shownRows);
    if (unseen.length > 0) untrack(() => activity.markSeen(unseen));
  });

  onMount(() => {
    if (probe) probeHeight = probe.clientHeight;
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => (settled = true));
    });
    const clock = setInterval(() => (now = Date.now()), CLOCK_MS);
    const stopKeepingFocus = root ? keepFocus(root) : undefined;
    return () => {
      stopKeepingFocus?.();
      cancelAnimationFrame(frame);
      clearInterval(clock);
      clearTimeout(settleTimer);
    };
  });

  function estimateLimit(kind: "popover" | "sheet"): number {
    const height = window.innerHeight;
    return kind === "popover"
      ? Math.min(POPOVER_CAP, height - 72) - 3
      : Math.min(height * 0.85 + LOTUS_METRICS.controls, height - 8) - 61;
  }

  function extend(id: SectionId) {
    clearTimeout(settleTimer);
    settling = null;
    extended = id;
  }

  async function collapse(returnFocus = true) {
    const id = extended;
    if (!id) return;
    const holdsFocus =
      !!root
        ?.querySelector(`[data-lotus-section="${id}"]`)
        ?.contains(document.activeElement) && !isToggle(id);
    extended = null;
    settling = id;
    filter = "all";
    query = "";
    detailId = null;
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => (settling = null), motionMs(SETTLE_MS));
    const scroller = root?.querySelector<HTMLElement>(
      `[data-lotus-section="${id}"] .scroller`,
    );
    if (scroller) scroller.scrollTop = 0;
    await tick();
    if (!returnFocus || !holdsFocus || !root) return;
    const target =
      root.querySelector<HTMLElement>(`[data-extend-toggle="${id}"]`) ??
      root.closest<HTMLElement>('[role="dialog"]');
    target?.focus({ preventScroll: true });
  }

  function isToggle(id: SectionId): boolean {
    return document.activeElement?.getAttribute("data-extend-toggle") === id;
  }

  function toggle(id: SectionId) {
    if (extended === id) void collapse();
    else extend(id);
  }

  async function toggleDetails(id: string) {
    const opening = detailId !== id;
    const shown = allocation.counts.activity;
    detailId = opening ? id : null;
    if (!opening || extended) return;
    await tick();
    if (allocation.counts.activity < shown) extend("activity");
  }

  function fix(need: StatusNeed) {
    const running = fixNeed(need);
    if (need.id === "conflicts") onClose();
    return running;
  }

  function findKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && query) {
      event.preventDefault();
      query = "";
      return;
    }
    if (event.key !== "Enter" || event.isComposing) return;
    if (matches.length === 0) {
      event.preventDefault();
      void newSpace();
      return;
    }
    if (!query.trim()) return;
    event.preventDefault();
    onClose();
    void goto(`/spaces/${matches[0].slug}`);
  }

  async function newSpace() {
    if (sealed || creating) return;
    creating = true;
    try {
      const space = await createSpace({ name: query.trim() || undefined });
      await invalidate("spaces:list");
      onClose();
      void goto(`/spaces/${space.slug}?new=1`);
    } catch (error) {
      void logError(`Couldn't create a space: ${errorDetails(error)}`);
      notice.error("Couldn't create the space", errorDetails(error), {
        label: "Retry",
        run: newSpace,
      });
    } finally {
      creating = false;
    }
  }
</script>

<div
  bind:this={root}
  class="panel"
  style={metricVars()}
  data-surface={surface}
  data-extended={extended ?? "none"}
>
  <div class="probe" aria-hidden="true">
    <div
      bind:this={probe}
      class="limit"
      data-surface={surface}
      bind:clientHeight={probeHeight}
    ></div>
  </div>

  {#if present.has("needs")}
    <LotusSection
      id="needs"
      label="Needs"
      total={needs.length}
      height={bodies.needs}
      canExtend={allocation.truncated.needs}
      extended={extended === "needs"}
      folded={extended !== null && extended !== "needs"}
      animate={settled}
      onToggle={() => toggle("needs")}
    >
      <ul>
        {#each shownNeeds as need (need.id)}
          <NeedRow {need} onFix={fix} />
        {/each}
      </ul>
    </LotusSection>
  {/if}

  <LotusSection
    id="activity"
    label="Activity"
    total={rows.length}
    height={bodies.activity}
    canExtend={allocation.truncated.activity}
    extended={extended === "activity"}
    folded={extended !== null && extended !== "activity"}
    animate={settled}
    onToggle={() => toggle("activity")}
    controls={activityControls}
  >
    {#if rows.length === 0}
      <p class="quiet">{QUIET_LINES[filter]}</p>
    {:else}
      <ul>
        {#each shownRows as row (row.id)}
          <ActivityRow
            {row}
            {now}
            expanded={detailId === row.id}
            onToggleDetails={toggleDetails}
            {onGo}
          />
        {/each}
      </ul>
    {/if}
  </LotusSection>

  {#if present.has("spaces")}
    <LotusSection
      id="spaces"
      label="Spaces"
      total={spaces.length}
      height={bodies.spaces}
      canExtend={allocation.truncated.spaces}
      extended={extended === "spaces"}
      folded={extended !== null && extended !== "spaces"}
      animate={settled}
      onToggle={() => toggle("spaces")}
      controls={spaceControls}
      persistentControls
    >
      {#if matches.length === 0}
        <p class="quiet">
          {query.trim()
            ? `No space matches “${query.trim()}”.`
            : "No spaces yet."}
        </p>
      {:else if shownSpaceItems > 0}
        <div class="tiles">
          <SpaceTiles
            spaces={shownSpaces}
            {scope}
            onChosen={onClose}
            showAll={allRowVisible(shownSpaceItems, showAllRow)}
            emptyText=""
          />
        </div>
      {/if}
    </LotusSection>
  {/if}

  <div class="view" data-lotus-section="density">
    <p class="view-label" id="lotus-view-label">View</p>
    <div class="segment" role="group" aria-labelledby="lotus-view-label">
      {#each MEMORY_LAYOUTS as layout (layout.id)}
        <button
          type="button"
          aria-pressed={memoryLayout.current === layout.id}
          class:on={memoryLayout.current === layout.id}
          onclick={() => setDensity(layout.id)}
        >
          {layout.label}
        </button>
      {/each}
    </div>
  </div>

  <button
    type="button"
    class="settings"
    data-lotus-section="settings"
    data-place="settings"
    onclick={() => onGo(SETTINGS_INDEX)}
  >
    <Glyph name="settings" size={18} />
    <span class="settings-label">Settings</span>
    <Glyph name="chevronRight" size={16} class="text-white/40" />
  </button>
</div>

{#snippet activityControls()}
  <div class="filters" role="group" aria-label="Show">
    {#each ACTIVITY_FILTERS as option (option.id)}
      <button
        type="button"
        aria-pressed={filter === option.id}
        class:on={filter === option.id}
        onclick={() => (filter = option.id)}
      >
        {option.label}<span class="n">{counts[option.id]}</span>
      </button>
    {/each}
  </div>
{/snippet}

{#snippet spaceControls()}
  <div class="find">
    <label class="field">
      <Glyph name="search" size={16} class="text-white/50" />
      <input
        type="search"
        bind:value={query}
        placeholder="Find a space"
        aria-label="Find a space"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        enterkeyhint="go"
        onkeydown={findKeydown}
      />
    </label>
    <button
      type="button"
      class="new"
      disabled={creating}
      onclick={() => void newSpace()}
    >
      <Glyph name="plus" size={16} />
      {query.trim()
        ? `Create “${query.trim().length > 14 ? `${query.trim().slice(0, 13)}…` : query.trim()}”`
        : "New space"}
    </button>
  </div>
{/snippet}

<style>
  .panel {
    position: relative;
    padding: var(--lotus-pad-top) 0 var(--lotus-pad-bottom);
  }

  .probe {
    position: absolute;
    top: 0;
    left: 0;
    width: 0;
    height: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .limit {
    width: 1px;
  }

  .limit[data-surface="sheet"] {
    height: calc(
      min(
          var(--sheet-max-height, 85dvh),
          calc(
            var(--app-visible-height, 100dvh) - var(--app-safe-area-top, 0px) -
              8px
          )
        ) -
        44px -
        max(
          1rem,
          calc(
            var(--app-safe-area-bottom, 0px) -
              var(--app-keyboard-inset-height, 0px)
          )
        )
    );
  }

  .limit[data-surface="popover"] {
    height: calc(min(820px, calc(100dvh - 72px)) - 2px);
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .tiles {
    padding: 0 4px;
  }

  .quiet {
    display: flex;
    height: var(--lotus-quiet);
    align-items: center;
    padding: 0 12px;
    font-size: 13px;
    line-height: 18px;
    color: rgb(255 255 255 / 0.5);
  }

  .view {
    display: flex;
    height: var(--lotus-view);
    align-items: center;
    gap: 12px;
    border-top: 1px solid rgb(255 255 255 / 0.07);
    margin: 0 12px;
  }

  .view-label {
    font-size: 12px;
    font-weight: 500;
    color: rgb(255 255 255 / 0.62);
  }

  .segment,
  .filters {
    display: flex;
    flex: 1;
    border-radius: 12px;
    background: rgb(255 255 255 / 0.05);
    padding: 2px;
  }

  .segment button,
  .filters button {
    height: 40px;
    flex: 1;
    border-radius: 10px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.62);
    transition:
      background-color 140ms,
      color 140ms;
  }

  .segment button.on,
  .filters button.on {
    background: rgb(255 255 255 / 0.12);
    color: white;
  }

  @media (hover: hover) {
    .segment button:hover:not(.on),
    .filters button:hover:not(.on) {
      color: rgb(255 255 255 / 0.9);
    }
  }

  .segment button:focus-visible,
  .filters button:focus-visible,
  .new:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .filters {
    margin: 8px 12px;
  }

  .filters .n {
    margin-left: 6px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.5);
  }

  .find {
    display: flex;
    height: 100%;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
  }

  .field {
    display: flex;
    height: 44px;
    min-width: 0;
    flex: 1;
    align-items: center;
    gap: 8px;
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
    background: var(--nk-surface);
    padding: 0 12px;
  }

  .field:focus-within {
    border-color: rgb(255 255 255 / 0.16);
  }

  .field input {
    min-width: 0;
    flex: 1;
    background: transparent;
    font-size: 14px;
    color: rgb(255 255 255 / 0.9);
    outline: none;
  }

  .field input::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  .field input::-webkit-search-cancel-button {
    display: none;
  }

  .new {
    display: inline-flex;
    height: 44px;
    flex: none;
    align-items: center;
    gap: 6px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: 9999px;
    padding: 0 14px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.8);
  }

  @media (hover: hover) {
    .new:hover:not(:disabled) {
      background: rgb(255 255 255 / 0.06);
      color: white;
    }
  }

  .new:disabled {
    color: rgb(255 255 255 / 0.5);
  }

  .settings {
    display: flex;
    width: calc(100% - 24px);
    height: var(--lotus-settings);
    align-items: center;
    gap: 12px;
    margin: 0 12px;
    border-top: 1px solid rgb(255 255 255 / 0.07);
    border-radius: 0 0 12px 12px;
    padding: 0 4px;
    text-align: left;
    color: rgb(255 255 255 / 0.72);
  }

  .settings-label {
    min-width: 0;
    flex: 1;
    font-size: 15px;
    color: rgb(255 255 255 / 0.92);
  }

  @media (hover: hover) {
    .settings:hover {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .settings:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }
</style>
