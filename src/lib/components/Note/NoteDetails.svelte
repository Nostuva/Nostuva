<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto, invalidate } from "$app/navigation";
  import { warn } from "@tauri-apps/plugin-log";
  import { memoryStore } from "$lib/memoryStore";
  import { listMemorySpaceIds, listSpaces } from "$lib/db";
  import { longPress } from "$lib/attachments/longPress";
  import { tagKey } from "$lib/utils/tagName";
  import { blockText, tagBlock } from "$lib/search/blocks";
  import { searchVaultNext } from "$lib/memoryStore/vaultSearchHandoff";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import { buildSearchUrl } from "$lib/utils/searchUrl";
  import { getSpaceLabel } from "$lib/utils/spaces";
  import SpaceGlyph from "$lib/components/Spaces/SpaceGlyph.svelte";
  import { notice } from "$runes";
  import { memoryDateLabel } from "$lib/components/MemoryDetail/sections/infoMetadata";
  import type { Memory } from "$lib/types/memories";
  import type { Space } from "$lib/types";
  import type { Editor, EditorEvents } from "@tiptap/core";
  import NoteQuickMenu from "./NoteQuickMenu.svelte";
  import TagAddField from "./TagAddField.svelte";
  import {
    cutTagName,
    lineCount,
    mapPlainChips,
    plainTagChips,
    removalMessage,
    restoreTagChips,
    type PlainChip,
  } from "./menus/tagRow";
  import type { NoteSpot } from "./panel/panelState";

  interface Props {
    memory: Memory;
    tags: string[];
    refreshKey: number;
    whenEditor: () => Promise<Editor | null>;
    onOpenPanel: (spot: NoteSpot) => void;
    onAddTag: () => void;
  }

  let { memory, tags, refreshKey, whenEditor, onOpenPanel, onAddTag }: Props =
    $props();

  const FOLD_LINES = 2;

  let row = $state<HTMLElement>();
  let tagMenu = $state<{ tag: string; anchor: HTMLElement } | null>(null);
  let spaces = $state<Space[]>([]);
  let busy = $state(false);
  let adding = $state(false);
  let expanded = $state(false);
  let visibleCount = $state(Number.POSITIVE_INFINITY);
  let pending = $state<string[]>([]);
  let fitRun = 0;

  const rowTags = $derived.by(() => {
    const keys = new Set(tags.map(tagKey));
    return [...tags, ...pending.filter(name => !keys.has(tagKey(name)))];
  });
  const shown = $derived(expanded ? rowTags : rowTags.slice(0, visibleCount));
  const hiddenCount = $derived(rowTags.length - shown.length);

  async function loadSpaces(memoryId: string) {
    if (!store.allows("spaces")) {
      spaces = [];
      return;
    }
    try {
      const [all, memberIds] = await Promise.all([
        listSpaces(),
        listMemorySpaceIds(memoryId),
      ]);
      const members = new Set(memberIds);
      spaces = all.filter(space => members.has(space.id));
    } catch {
      spaces = [];
    }
  }

  const store = memoryStore();
  const scope = getProtectedScope();

  async function refresh(memoryId = memory.id) {
    await Promise.all([
      store.refresh(memoryId),
      store.sealed ? Promise.resolve() : invalidate("memories:list"),
    ]);
  }

  async function addTag(name: string) {
    pending = [...pending, name];
    try {
      await store.tags.attach(memory.id, [name], "row");
      await refresh();
    } catch (error) {
      void warn(`Couldn't add tag to [${memory.id}]: ${String(error)}`);
      notice.error("Couldn't add the tag", "Try again.");
    } finally {
      pending = pending.filter(item => item !== name);
    }
  }

  function trackChips(editor: Editor, initial: PlainChip[]) {
    let chips = initial;
    function follow({ transaction }: EditorEvents["transaction"]) {
      chips = mapPlainChips(chips, transaction.mapping);
    }
    function stop() {
      editor.off("transaction", follow);
      editor.off("destroy", stop);
    }
    editor.on("transaction", follow);
    editor.on("destroy", stop);
    return { current: () => chips, stop };
  }

  async function restoreTag(
    memoryId: string,
    tag: string,
    explicit: boolean,
    editor: Editor,
    tracked: ReturnType<typeof trackChips>,
  ) {
    tracked.stop();
    const transaction = editor.isDestroyed
      ? null
      : restoreTagChips(editor.state, tracked.current());
    if (transaction) editor.view.dispatch(transaction);
    if (explicit || !transaction) {
      await store.tags.attach(memoryId, [tag], "row");
    }
    await refresh(memoryId);
  }

  async function removeTag(tag: string) {
    if (busy) return;
    busy = true;
    try {
      const memoryId = memory.id;
      const editor = await whenEditor();
      if (!editor || editor.isDestroyed) throw new Error("editor unavailable");
      const { explicit } = await store.tags.removeFromRow(memoryId, tag);
      const { transaction, chips } = plainTagChips(editor.state, tag);
      if (transaction.docChanged) editor.view.dispatch(transaction);
      const tracked = trackChips(editor, chips);
      const title = store.sealed
        ? "Removed the tag"
        : removalMessage(tag, chips.length);
      notice.undo(title, () =>
        restoreTag(memoryId, tag, explicit, editor, tracked),
      );
      await refresh(memoryId);
    } catch (error) {
      void warn(`Couldn't remove tag from [${memory.id}]: ${String(error)}`);
      notice.error("Couldn't remove the tag", "Try again.");
    } finally {
      busy = false;
    }
  }

  function searchTag(tag: string) {
    if (scope)
      searchVaultNext(scope.spaceId, scope.epoch, blockText(tagBlock(tag)));
    void goto(store.sealed ? store.home : buildSearchUrl([tagBlock(tag)]));
  }

  function keepFocus(event: MouseEvent) {
    event.preventDefault();
  }

  function openTagMenu(tag: string, anchor: HTMLElement) {
    tagMenu = { tag, anchor };
  }

  function openAdd() {
    onAddTag();
    adding = true;
  }

  function overflows() {
    return !!row && lineCount(row.children) > FOLD_LINES;
  }

  async function fit() {
    const run = ++fitRun;
    if (expanded) {
      visibleCount = Number.POSITIVE_INFINITY;
      return;
    }
    visibleCount = rowTags.length;
    await tick();
    if (run !== fitRun || !overflows()) return;
    let guard = rowTags.length + 2;
    while (visibleCount > 0 && overflows() && guard-- > 0) {
      visibleCount -= 1;
      await tick();
      if (run !== fitRun) return;
    }
  }

  $effect(() => {
    void refreshKey;
    void loadSpaces(memory.id);
  });

  $effect(() => {
    void rowTags.length;
    void spaces.length;
    void expanded;
    void adding;
    void row;
    void fit();
  });

  onMount(() => {
    let width = 0;
    const observer = new ResizeObserver(entries => {
      const next = Math.round(entries[0]?.contentRect.width ?? 0);
      if (next === width) return;
      width = next;
      void fit();
    });
    if (row) observer.observe(row);
    return () => {
      observer.disconnect();
      tagMenu = null;
    };
  });
</script>

<div class="details" aria-label="Note details" bind:this={row}>
  <button
    type="button"
    class="chip date"
    onmousedown={keepFocus}
    onclick={() => onOpenPanel("date")}
    aria-haspopup="dialog"
  >
    {memoryDateLabel(memory)}
  </button>
  {#each spaces as space (space.id)}
    <button
      type="button"
      class="chip space"
      onmousedown={keepFocus}
      onclick={() => onOpenPanel("spaces")}
      aria-haspopup="dialog"
    >
      <SpaceGlyph {space} size={12} /><span>{getSpaceLabel(space)}</span>
    </button>
  {/each}
  {#each shown as tag (tagKey(tag))}
    <button
      type="button"
      class="chip tag"
      title={tag}
      disabled={busy}
      {@attach longPress({
        onLongPress: event =>
          openTagMenu(
            tag,
            (event.target as HTMLElement).closest("button") as HTMLElement,
          ),
      })}
      onclick={() => searchTag(tag)}
      oncontextmenu={event => {
        event.preventDefault();
        openTagMenu(tag, event.currentTarget);
      }}
      onkeydown={event => {
        if (
          event.key === "ContextMenu" ||
          (event.shiftKey && event.key === "F10")
        ) {
          event.preventDefault();
          openTagMenu(tag, event.currentTarget);
        }
      }}
      aria-haspopup="menu"
      aria-expanded={tagMenu?.tag === tag}
    >
      <span class="mark" aria-hidden="true"
        ><span class="dot tag-dot"></span><span
          class="cross"
          role="presentation"
          onclick={event => {
            event.stopPropagation();
            void removeTag(tag);
          }}>×</span
        ></span
      ><span class="name">{cutTagName(tag)}</span>
    </button>
  {/each}
  {#if hiddenCount > 0}
    <button
      type="button"
      class="chip more"
      onmousedown={keepFocus}
      onclick={() => (expanded = true)}
    >
      +{hiddenCount} more
    </button>
  {:else if expanded}
    <button
      type="button"
      class="chip more"
      onmousedown={keepFocus}
      onclick={() => (expanded = false)}
    >
      Show less
    </button>
  {/if}
  {#if adding}
    <TagAddField
      onNote={rowTags}
      onAdd={name => void addTag(name)}
      onClose={() => (adding = false)}
    />
  {:else}
    <button
      type="button"
      class="chip add"
      aria-label="Add tag"
      disabled={busy}
      onclick={openAdd}
    >
      +
    </button>
  {/if}
</div>

{#if tagMenu}
  <NoteQuickMenu
    anchor={tagMenu.anchor}
    label={`Tag ${tagMenu.tag}`}
    heading={`#${tagMenu.tag}`}
    actions={[
      {
        label: "Search this tag",
        run: () => {
          if (tagMenu) searchTag(tagMenu.tag);
        },
      },
      {
        label: "Remove tag",
        danger: true,
        run: () => {
          if (tagMenu) void removeTag(tagMenu.tag);
        },
      },
    ]}
    onClose={() => {
      tagMenu = null;
    }}
  />
{/if}

<style>
  .details {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    margin: 2px 0 10px;
    isolation: isolate;
  }

  .chip {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    max-width: 100%;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgb(255 255 255 / 0.66);
    font-size: 13px;
    line-height: 20px;
    text-align: left;
    white-space: nowrap;
    -webkit-tap-highlight-color: transparent;
  }

  .chip::after {
    content: "";
    position: absolute;
    z-index: -1;
    top: -12px;
    right: -8px;
    bottom: -12px;
    left: -8px;
    min-width: 44px;
  }

  .chip:active:not(:disabled) {
    color: var(--nk-cyan-soft);
  }

  @media (hover: hover) {
    .chip:hover:not(:disabled) {
      color: var(--nk-cyan-soft);
    }
  }

  .chip:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 3px;
  }

  .date {
    color: rgb(255 255 255 / 0.55);
    font-variant-numeric: tabular-nums;
  }

  .dot {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 50%;
  }

  .tag-dot {
    background: var(--nk-cyan-soft);
  }

  .mark {
    position: relative;
    display: grid;
    width: 6px;
    height: 6px;
    flex: none;
    place-items: center;
  }

  .cross {
    position: absolute;
    top: 50%;
    left: 50%;
    display: none;
    width: 16px;
    height: 16px;
    place-items: center;
    border-radius: 50%;
    color: rgb(255 255 255 / 0.85);
    font-size: 14px;
    line-height: 1;
    transform: translate(-50%, -50%);
  }

  @media (hover: hover) and (pointer: fine) {
    .tag:hover:not(:disabled) .tag-dot {
      opacity: 0;
    }

    .tag:hover:not(:disabled) .cross {
      display: grid;
    }

    .cross:hover {
      background: rgb(239 68 68 / 0.3);
      color: #ffd6d6;
    }
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .more {
    color: rgb(255 255 255 / 0.5);
  }

  .add {
    width: 20px;
    justify-content: center;
    font-size: 20px;
    line-height: 1;
  }

  .add::after {
    left: -12px;
    right: -12px;
  }
</style>
