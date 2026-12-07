<script lang="ts">
  import { spaceStore } from "$lib/memoryStore/spaceStore";
  import { memoryStore } from "$lib/memoryStore";
  import { onMount, tick } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { check, lock, search, plus } from "$icons";
  import {
    listSpaces,
    listMemorySpaceIds,
    addMemoriesToSpace,
    resolveLockedSpacesByPassword,
    addMemoriesToLockedSpace,
    createSpace,
  } from "$lib/db";
  import type { Space, LockedSpaceCandidate } from "$lib/types";
  import { getSpaceLabel, spaceGlyph } from "$lib/utils/spaces";

  let {
    memoryId,
    variant = "sheet",
    onChange,
  }: {
    memoryId: string;
    variant?: "sheet" | "panel" | "details";
    onChange?: () => void;
  } = $props();
  let loadedSpaces = $state<Space[]>([]);
  let expanded = $state(false);
  let searchField = $state<HTMLInputElement>();
  let addButton = $state<HTMLButtonElement>();
  const memberships = $derived(
    loadedSpaces.filter(space => memberSpaceIds.has(space.id)),
  );
  let loading = $state(true);
  let memberSpaceIds = $state<Set<string>>(new Set());
  let query = $state("");
  let busySpaceId = $state<string | null>(null);
  let statusMessage = $state("");
  let failed = $state(false);
  let lockedCandidates = $state<LockedSpaceCandidate[]>([]);
  let resolvedPassword = $state("");
  let loadingResolve = $state(false);
  let creating = $state(false);
  let savingNewSpace = $state(false);
  let newSpaceName = $state("");
  let createdSlug = $state("");
  let nameInput = $state<HTMLInputElement>();
  const isPasswordMode = $derived(query.startsWith("**"));
  const visibleSpaces = $derived(
    isPasswordMode
      ? lockedCandidates
      : loadedSpaces.filter(s =>
          getSpaceLabel(s).toLowerCase().includes(query.trim().toLowerCase()),
        ),
  );

  const store = memoryStore();
  const placement = spaceStore();

  async function togglePicker() {
    expanded = !expanded;
    await tick();
    if (expanded) searchField?.focus();
    else addButton?.focus();
  }

  async function refresh() {
    if (!store.allows("spaces")) return;
    const [spaces, memberIds] = await Promise.all([
      listSpaces(),
      listMemorySpaceIds(memoryId),
    ]);
    loadedSpaces = spaces;
    memberSpaceIds = new Set(memberIds);
  }

  onMount(() => {
    void refresh()
      .catch(() => {
        failed = true;
        statusMessage = "Couldn't load spaces. Reopen this panel to try again.";
      })
      .finally(() => (loading = false));
  });

  async function handleSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && query) {
      query = "";
      e.preventDefault();
      return;
    }
    if (
      e.key !== "Enter" ||
      !isPasswordMode ||
      loadingResolve ||
      !store.allows("spaces")
    )
      return;
    const password = query.slice(2).trim();
    if (!password) return;
    loadingResolve = true;
    statusMessage = "";
    failed = false;
    try {
      lockedCandidates = await resolveLockedSpacesByPassword(password);
      resolvedPassword = password;
      if (!lockedCandidates.length)
        statusMessage = "No locked space matches that password";
    } catch (e) {
      failed = true;
      statusMessage =
        e instanceof Error ? e.message : "Couldn't check locked spaces";
    } finally {
      loadingResolve = false;
    }
  }

  async function toggleSpace(space: Space | LockedSpaceCandidate) {
    if (busySpaceId || savingNewSpace || !store.allows("spaces")) return;
    busySpaceId = space.id;
    createdSlug = "";
    statusMessage = "";
    failed = false;
    const wasMember = memberSpaceIds.has(space.id);
    try {
      if (wasMember)
        await placement.remove(
          {
            id: space.id,
            is_automatic:
              "is_automatic" in space ? space.is_automatic : undefined,
          },
          memoryId,
          refresh,
        );
      else if (isPasswordMode)
        await addMemoriesToLockedSpace(space.id, [memoryId], resolvedPassword);
      else await addMemoriesToSpace(space.id, [memoryId]);
      await refresh();
      onChange?.();
      if (isPasswordMode)
        lockedCandidates =
          await resolveLockedSpacesByPassword(resolvedPassword);
      statusMessage = `${wasMember ? "Removed from" : "Added to"} ${getSpaceLabel(space)}`;
    } catch (e) {
      failed = true;
      statusMessage =
        e instanceof Error ? e.message : "Couldn't update the space";
    } finally {
      busySpaceId = null;
    }
  }

  async function startCreating() {
    createdSlug = "";
    creating = true;
    await tick();
    nameInput?.focus();
  }

  async function addSpace() {
    if (savingNewSpace || busySpaceId || !store.allows("spaces")) return;
    savingNewSpace = true;
    statusMessage = "";
    failed = false;
    try {
      const created = await createSpace({
        name: newSpaceName.trim(),
        memory_ids: [memoryId],
      });
      await refresh();
      onChange?.();
      query = "";
      newSpaceName = "";
      creating = false;
      createdSlug = created.slug;
      statusMessage = "Space created and memory added";
    } catch (e) {
      failed = true;
      statusMessage =
        e instanceof Error ? e.message : "Couldn't create the space";
    } finally {
      savingNewSpace = false;
    }
  }
</script>

<section
  class="spaces-selector"
  class:panel={variant === "panel"}
  aria-label="Spaces"
  aria-busy={loading}
>
  {#if variant === "details"}
    <header class="min-h-8 text-[12.5px] font-medium text-white/62">
      Spaces
    </header>
    <div class="flex flex-wrap items-center gap-2 pt-1">
      {#each memberships as space (space.id)}
        <span
          class="inline-flex min-h-9 items-center gap-2 rounded-[10px] bg-white/5 pr-3 pl-1.5 text-[13px]"
        >
          <span
            class="grid size-6 place-items-center rounded-[7px] bg-white/8"
            aria-hidden="true">{spaceGlyph(space)}</span
          >
          {getSpaceLabel(space)}
        </span>
      {/each}
      <button
        type="button"
        bind:this={addButton}
        class="detail-link"
        aria-expanded={expanded}
        onclick={togglePicker}
        >{expanded ? "Close spaces" : "Add to a space"}</button
      >
    </div>
  {:else}
    <h3><span>Spaces</span></h3>
  {/if}
  {#if variant !== "details" || expanded}
    <div class="search-field">
      <Icon icon={search} class="size-4" />
      <input
        type={isPasswordMode ? "password" : "search"}
        bind:this={searchField}
        bind:value={query}
        onkeydown={handleSearchKeydown}
        placeholder="Search spaces…"
        aria-label="Search spaces"
        autocomplete="off"
      />
    </div>
    {#if isPasswordMode}<p class="hint">
        Press Enter to unlock spaces that match your password.
      </p>{/if}
    {#if loadingResolve}<p role="status" class="hint">Resolving…</p>{/if}
    <ul>
      {#each visibleSpaces as space (space.id)}
        {@const selected = memberSpaceIds.has(space.id)}
        <li>
          <button
            type="button"
            class="space-row"
            role="checkbox"
            aria-checked={selected}
            disabled={busySpaceId !== null || savingNewSpace}
            onclick={() => toggleSpace(space)}
          >
            <span class="space-dot" aria-hidden="true"
              >{#if isPasswordMode}<Icon
                  icon={lock}
                  class="size-3"
                />{:else}{spaceGlyph(space)}{/if}</span
            >
            <span class="space-name" data-copy="Space name"
              >{getSpaceLabel(space)}</span
            >
            <span class="count"
              >{space.memory_count}
              {space.memory_count === 1 ? "memory" : "memories"}</span
            >
            <span class="checkbox" class:selected
              >{#if selected}<Icon icon={check} class="size-3.5" />{/if}</span
            >
          </button>
        </li>
      {/each}
      {#if loading}<li class="empty" role="status">Loading spaces…</li>
      {:else if !visibleSpaces.length && !loadingResolve}<li class="empty">
          {isPasswordMode
            ? "Unlock a space to add this memory"
            : query
              ? "No matching spaces"
              : "No spaces yet"}
        </li>{/if}
    </ul>
    {#if creating}
      <form
        onsubmit={e => {
          e.preventDefault();
          void addSpace();
        }}
      >
        <input
          bind:this={nameInput}
          bind:value={newSpaceName}
          placeholder="Name this space"
          aria-label="Space name"
          disabled={savingNewSpace}
        />
        <div>
          <button type="submit" disabled={savingNewSpace}
            >{savingNewSpace ? "Creating…" : "Create and add"}</button
          ><button
            type="button"
            disabled={savingNewSpace}
            onclick={() => (creating = false)}>Cancel</button
          >
        </div>
      </form>
    {:else}
      <button type="button" class="new-space" onclick={startCreating}
        ><Icon icon={plus} class="size-4" />New space</button
      >
    {/if}
  {/if}
  {#if statusMessage}<p
      class="status"
      class:failed
      role={failed ? "alert" : "status"}
    >
      {statusMessage}
      {#if createdSlug && statusMessage === "Space created and memory added"}<a
          href="/spaces/{createdSlug}">Open</a
        >{/if}
    </p>{/if}
</section>

<style>
  h3 {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin: 0 0 1rem;
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
    font-size: 0.6875rem;
    font-weight: 500;
    letter-spacing: 0.18em;
    text-transform: uppercase;
  }
  h3::before,
  h3::after {
    content: "";
    height: 1px;
    flex: 1;
    background: var(--nk-hairline);
  }
  .search-field {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.75rem;
    border: 1px solid color-mix(in srgb, var(--nk-paper) 35%, transparent);
    border-radius: 0.625rem;
    background: var(--nk-surface);
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
  }
  input {
    min-width: 0;
    width: 100%;
    min-height: 2.75rem;
    background: transparent;
    color: var(--nk-paper);
    font-size: 0.875rem;
  }
  input::placeholder {
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
  }
  .search-field:focus-within {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }
  .search-field input {
    outline: 0;
  }
  ul {
    max-height: 13.5rem;
    margin-top: 0.5rem;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  li {
    border-bottom: 1px solid var(--nk-hairline);
  }
  li:last-child {
    border: 0;
  }
  button {
    cursor: pointer;
  }
  .space-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    min-height: 3.25rem;
    text-align: left;
  }
  .space-row:hover {
    background: var(--nk-surface);
  }
  .space-dot {
    display: grid;
    place-items: center;
    width: 1.5rem;
    height: 1.5rem;
    flex-shrink: 0;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.08);
    font-size: 0.85rem;
    line-height: 1;
    color: rgb(255 255 255 / 0.85);
  }
  .space-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.875rem;
    color: var(--nk-paper);
  }
  .count {
    flex-shrink: 0;
    font-size: 0.75rem;
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
  }
  .checkbox {
    display: grid;
    place-items: center;
    width: 1.25rem;
    height: 1.25rem;
    flex-shrink: 0;
    border: 1.5px solid color-mix(in srgb, var(--nk-paper) 45%, transparent);
    border-radius: 50%;
  }
  .checkbox.selected {
    border-color: var(--nk-cyan);
    background: var(--nk-cyan);
    color: var(--nk-base);
  }
  .new-space {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
    font-size: 0.875rem;
  }
  .empty,
  .hint,
  .status {
    color: color-mix(in srgb, var(--nk-paper) 65%, transparent);
    font-size: 0.75rem;
    line-height: 1.5;
    padding: 0.5rem 0;
  }
  .failed {
    color: #fca5a5;
  }
  form {
    margin-top: 0.5rem;
  }
  form input {
    padding: 0 0.75rem;
    border: 1px solid color-mix(in srgb, var(--nk-paper) 35%, transparent);
    border-radius: 0.5rem;
  }
  form > div {
    display: flex;
    gap: 1rem;
  }
  form button {
    min-height: 2.75rem;
    font-size: 0.8125rem;
  }
  button:focus-visible,
  form input:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }
  :disabled {
    cursor: wait;
    opacity: 0.5;
  }

  .panel h3 {
    margin: 0;
    padding-inline: 2px;
    font-family: var(--font-sans);
    font-weight: 500;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    letter-spacing: 0.02em;
    text-transform: none;
  }
  .panel h3::before,
  .panel h3::after {
    content: none;
  }
  .panel .search-field {
    padding: 0 2px;
    border: 0;
    border-bottom: 1px solid rgb(255 255 255 / 0.28);
    border-radius: 0;
    background: transparent;
    transition: border-color 150ms ease;
  }
  .panel .search-field:focus-within {
    border-bottom-color: var(--nk-cyan);
    outline: 0;
  }
  .panel input {
    min-height: var(--panel-control, 36px);
    color: rgb(255 255 255 / 0.92);
  }
  .panel ul {
    max-height: none;
    overflow: visible;
  }
  .panel li {
    border: 0;
  }
  .panel .space-row {
    min-height: var(--panel-control, 36px);
    padding-inline: 2px;
    border-radius: 9px;
  }
  .panel .space-name {
    color: rgb(255 255 255 / 0.9);
  }
  .panel .count {
    color: rgb(255 255 255 / 0.5);
  }
  .panel .new-space {
    min-height: var(--panel-control, 36px);
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.74);
  }
  .panel form input {
    border: 0;
    border-bottom: 1px solid rgb(255 255 255 / 0.28);
    border-radius: 0;
  }
  @media (hover: hover) {
    .panel .space-row:hover {
      background: rgb(255 255 255 / 0.08);
    }
  }
</style>
