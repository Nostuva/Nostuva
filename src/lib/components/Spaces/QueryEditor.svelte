<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { goto, invalidate } from "$app/navigation";
  import { goBack } from "$lib/utils/navigationHistory";
  import SearchField from "$lib/components/Shell/SearchField.svelte";
  import QueryTokens from "$lib/components/Shell/QueryTokens.svelte";
  import { SearchModel } from "$lib/components/Shell/search.svelte";
  import { MemoryGrid, setMemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import type { SpaceDetail } from "$lib/db";
  import type { Memory } from "$lib/types";
  import {
    type AutomaticSpaceQuery,
    type SpaceQueryPreview,
    type RemovedSpaceMemory,
  } from "$lib/commands/automaticSpaces";
  import { spaceStore } from "$lib/memoryStore/spaceStore";
  import type { TagPoolEntry } from "$lib/commands/tagPool";
  import { parseSearchText } from "$lib/commands/search";
  import { blocksText } from "$lib/search/blocks";
  import { savedSpaceQuery, remapPinnedDates } from "$lib/spaces/query";
  import { spaceNotice } from "$lib/spaces/notice.svelte";
  import {
    keepSpaceEditorDraft,
    takeSpaceEditorDraft,
  } from "$lib/spaces/editorDraft";
  import QueryPreviewGrid from "./QueryPreviewGrid.svelte";

  let {
    space,
    href,
    privatePool,
  }: {
    space: SpaceDetail;
    href?: string;
    privatePool?: (prefix: string) => TagPoolEntry[];
  } = $props();
  const store = spaceStore();
  const home = $derived(href ?? `/spaces/${space.slug}`);
  const grid = new MemoryGrid();
  grid.selectable = false;
  setMemoryGrid(grid);
  const model = new SearchModel(
    true,
    untrack(() => privatePool),
  );
  const saved = untrack(() => savedSpaceQuery(space.query_string)!);
  let baseline = $state<AutomaticSpaceQuery>(saved);
  let draft = $state<AutomaticSpaceQuery>(saved);
  let restored = $state<string[]>([]);
  let removed = $state<RemovedSpaceMemory[]>([]);
  let memories = $state<Memory[]>([]);
  let preview = $state<SpaceQueryPreview | null>(null);
  let tab = $state<"matches" | "joining" | "leaving" | "removed">("matches");
  let pending = $state(true);
  let saving = $state(false);
  let failure = $state("");
  let ready = $state(false);
  let retry = $state(0);
  let request = 0;
  const changed = $derived(
    JSON.stringify(draft) !== JSON.stringify(baseline) ||
      restored.length > 0 ||
      model.text !== blocksText(baseline.blocks),
  );
  const queryChanged = $derived(
    JSON.stringify(draft) !== JSON.stringify(baseline),
  );
  const dirty = $derived(queryChanged || restored.length > 0);
  const availableRemoved = $derived(
    removed.filter(item => !restored.includes(item.memory_id)),
  );
  const matching = $derived(new Set(preview?.memory_ids));
  const joining = $derived(new Set(preview?.joining));
  const leaving = $derived(new Set(preview?.leaving));
  const shown = $derived(
    memories.filter(memory =>
      tab === "joining"
        ? joining.has(memory.id)
        : tab === "leaving"
          ? leaving.has(memory.id)
          : !store.sealed || matching.has(memory.id),
    ),
  );
  const joiningCount = $derived(preview?.joining.length ?? 0);
  const leavingCount = $derived(preview?.leaving.length ?? 0);
  const tabs = $derived(
    [
      {
        id: "matches",
        label: "Matches",
        count: `${preview?.memory_ids.length ?? 0}`,
      },
      {
        id: "joining",
        label: "Would join",
        count: joiningCount ? `+${joiningCount}` : "0",
      },
      {
        id: "leaving",
        label: store.sealed ? "Need review" : "Would leave",
        count: leavingCount ? `−${leavingCount}` : "0",
      },
      {
        id: "removed",
        label: "Removed by hand",
        count: `${availableRemoved.length}`,
      },
    ].filter(
      tab => !store.sealed || tab.id === "matches" || tab.id === "leaving",
    ),
  );
  onMount(() => {
    if (store.sealed) {
      model.showBlocks(saved.blocks);
      ready = true;
      model.focus();
      return;
    }
    const readiness = listen("search:semantic-settled", () => retry++).catch(
      error => {
        void logError(
          `Couldn't listen for automatic space meaning matches: ${String(error)}`,
        );
        return () => {};
      },
    );
    const previous = takeSpaceEditorDraft(space.id);
    if (previous) {
      draft = previous.query;
      restored = previous.restored;
      model.showBlocks(draft.blocks);
      model.text = previous.text;
    } else model.showBlocks(saved.blocks);
    ready = true;
    model.focus();
    void store
      .removed(space.id)
      .then(rows => {
        removed = rows;
      })
      .catch(error => {
        failure = store.sealed
          ? "Protected search could not be saved"
          : String(error);
      });
    return () => {
      void readiness.then(stop => stop());
    };
  });
  $effect(() => {
    if (!ready) return;
    const text = model.text;
    const restoring = [...restored];
    void retry;
    const ticket = ++request;
    pending = true;
    const timer = setTimeout(() => {
      void check(text, restoring, ticket);
    }, 150);
    return () => {
      clearTimeout(timer);
      request++;
    };
  });
  async function check(text: string, restoring: string[], ticket: number) {
    try {
      const parsed = await parseSearchText(text);
      if (parsed.blocks.some(item => item.error) || parsed.rest.trim())
        throw new Error("Finish this search term");
      if (ticket !== request) return;
      const blocks = parsed.blocks.map(item => item.block);
      const next = {
        blocks,
        color: saved.color,
        pinned_dates: remapPinnedDates(saved, blocks),
      };
      const result = await store.previewQuery(space.id, next, restoring);
      if (ticket !== request) return;
      draft = result.query;
      preview = result;
      memories = result.memories;
      failure = "";
    } catch (error) {
      if (ticket === request)
        failure = store.sealed
          ? "Protected search could not be checked"
          : String(error);
    } finally {
      if (ticket === request) pending = false;
    }
  }
  function restore(item: RemovedSpaceMemory) {
    restored = [...restored, item.memory_id];
    spaceNotice.show(
      `Restored “${item.title || "Untitled memory"}”`,
      "Undo",
      () => {
        restored = restored.filter(id => id !== item.memory_id);
      },
    );
  }
  function revert() {
    restored = [];
    draft = saved;
    model.showBlocks(saved.blocks);
  }
  async function cancel() {
    if (!store.sealed && (dirty || changed)) {
      const previous = {
        query: draft,
        text: model.text,
        restored: [...restored],
      };
      spaceNotice.show("Discarded", "Undo", () => {
        keepSpaceEditorDraft(space.id, previous);
        return goto(`${home}?edit=search`);
      });
    }
    if (store.sealed) await goto(home, { replaceState: true });
    else await goBack(home);
  }
  async function save() {
    if (!dirty || pending || failure || !draft.blocks.length || saving) return;
    saving = true;
    try {
      await store.saveQuery(space.id, draft, restored);
      if (store.sealed) {
        await invalidate("vault:space");
        await goto(home, { replaceState: true });
        return;
      }
      await Promise.all([
        invalidate("space:detail"),
        invalidate("spaces:list"),
        invalidate("memories:list"),
      ]);
      spaceNotice.show(
        `Search saved${preview?.joining.length || preview?.leaving.length ? ` · ${preview.joining.length} joined, ${preview.leaving.length} left` : ""}`,
      );
      if (store.sealed) await goto(home, { replaceState: true });
      else await goBack(home);
    } catch (error) {
      failure = store.sealed
        ? "Protected search could not be saved"
        : String(error);
    } finally {
      saving = false;
    }
  }
  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      void cancel();
    }
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      void save();
    }
  }
</script>

<svelte:window onkeydown={keydown} />
<section class="query-editor" aria-label="Edit search">
  <header class="editor-head">
    <h1 class="nk-title">Edit search</h1>
    <div class="editor-actions">
      <button
        type="button"
        onclick={() => {
          void cancel();
        }}>Cancel</button
      ><button
        type="button"
        class="save"
        disabled={!dirty ||
          pending ||
          !!failure ||
          !draft.blocks.length ||
          saving}
        onclick={() => {
          void save();
        }}>{saving ? "Saving…" : "Save"}</button
      >
    </div>
  </header>
  <div class="query-field">
    <SearchField
      {model}
      surface="row"
      context={{ kind: "library" }}
      scope={null}
      {grid}
    />
  </div>
  <div
    class="progress"
    data-pending={pending}
    aria-label={pending ? "Checking search" : undefined}
  ></div>
  <QueryTokens
    scope={null}
    value={draft.blocks}
    readonly
    pinned={draft.pinned_dates}
  />
  {#if preview}<p class="summary" aria-live="polite">
      {preview.memory_ids.length} match now{#if dirty && joiningCount}<span
          class="plus">+{joiningCount}</span
        >{/if}{#if dirty && leavingCount}<span class="minus"
          >−{leavingCount}</span
        >{/if}
    </p>{/if}
  {#if dirty}<button type="button" class="revert" onclick={revert}
      >Revert</button
    >{/if}
  {#if !draft.blocks.length}<p class="nk-meta">
      Add a word, a #tag or an @date to see what it finds.
    </p>{/if}
  {#if failure}<p class="nk-meta" role="alert">
      Couldn't check this search <button type="button" onclick={() => retry++}
        >Try again</button
      >
    </p>{/if}
  {#if store.sealed}
    <p class="nk-meta">
      The preview shows memories already in this space. New matches from the
      library join after saving.
    </p>
  {/if}
  <nav class="tabs" aria-label="Search preview">
    {#each tabs as item (item.id)}
      <button
        type="button"
        aria-current={tab === item.id ? "page" : undefined}
        onclick={() => (tab = item.id as typeof tab)}
        >{item.label} <span class="count">{item.count}</span></button
      >
    {/each}
  </nav>
  {#if tab === "removed"}
    {#each availableRemoved as item (item.memory_id)}<div class="removed-row">
        <span
          >{item.title || "Untitled memory"}{#if !item.available}<small
              >Unavailable</small
            >{/if}</span
        >{#if item.available}<button type="button" onclick={() => restore(item)}
            >Restore</button
          >{/if}
      </div>{:else}<p class="empty">Nothing was removed by hand.</p>{/each}
  {:else if shown.length}<QueryPreviewGrid memories={shown} {preview} />
  {:else if !pending}<p class="empty">
      {tab === "joining"
        ? "Nothing new would join."
        : tab === "leaving"
          ? store.sealed
            ? "No memories need review."
            : "Nothing would leave."
          : "Nothing matches yet. New memories that match will join."}
    </p>{/if}
</section>

<style>
  .query-editor {
    position: relative;
    z-index: 1;
    max-width: 1280px;
    margin: auto;
    padding: calc(var(--app-safe-area-top, 0px) + 62px) 28px 140px;
  }
  .editor-head {
    display: flex;
    gap: 20px;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 26px;
  }
  h1 {
    font-size: 2rem;
  }
  .editor-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  button {
    min-height: 44px;
    padding: 0 12px;
    font-size: 0.8125rem;
    color: #d9e1e9;
  }
  button:focus-visible {
    outline: 1px solid #8cddff;
    outline-offset: 2px;
  }
  button:disabled {
    opacity: 0.45;
  }
  .save {
    border-radius: 999px;
    background: #a5def4;
    color: #101a23;
  }
  .query-field {
    position: relative;
    max-width: 760px;
    z-index: 10;
  }
  .progress {
    height: 2px;
    margin: 9px 0 14px;
    background: transparent;
  }
  .progress[data-pending="true"] {
    background: #8cddff;
    animation: checking 900ms ease-in-out infinite alternate;
  }
  .summary {
    margin: 6px 0 0;
    font-size: 0.8125rem;
    color: rgb(255 255 255 / 0.6);
    font-variant-numeric: tabular-nums;
  }
  .plus {
    margin-left: 8px;
    color: var(--nk-cyan);
  }
  .minus {
    margin-left: 4px;
    color: rgb(255 255 255 / 0.55);
  }
  .count {
    margin-left: 2px;
    opacity: 0.7;
    font-variant-numeric: tabular-nums;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin: 24px 0 20px;
    border-bottom: 1px solid var(--nk-hairline);
  }
  .tabs button[aria-current="page"] {
    color: #a5def4;
    border-bottom: 1px solid currentColor;
  }
  .empty {
    padding: 64px 0;
    text-align: center;
    color: #b9c8d3;
    font-family: var(--font-serif);
  }
  .removed-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 14px 0;
    border-bottom: 1px solid var(--nk-hairline);
  }
  small {
    display: block;
    color: #a8b5c1;
  }
  .removed-row button,
  .revert {
    color: #8cddff;
  }
  @keyframes checking {
    to {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .progress {
      animation: none !important;
    }
  }
  @media (max-width: 639px) {
    .query-editor {
      padding: calc(var(--app-safe-area-top, 0px) + 24px) 16px
        calc(150px + var(--app-keyboard-inset-height, 0px));
    }
    .editor-actions {
      position: fixed;
      bottom: calc(
        var(--app-keyboard-inset-height, 0px) +
          max(
            16px,
            calc(
              var(--app-safe-area-bottom, 0px) -
                var(--app-keyboard-inset-height, 0px)
            )
          )
      );
      left: 12px;
      right: 12px;
      z-index: 20;
      justify-content: space-between;
      padding: 8px;
      background: #06080c;
      border-radius: 16px;
    }
    .editor-actions .save {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .tabs {
      gap: 0;
    }
    .tabs button {
      padding: 0 8px;
    }
  }
</style>
