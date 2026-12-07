<script lang="ts">
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { invalidate } from "$app/navigation";
  import Icon from "$lib/components/Icon.svelte";
  import { lock, check } from "$icons";
  import {
    listSpaces,
    addMemoriesToSpace,
    resolveLockedSpacesByPassword,
    addMemoriesToLockedSpace,
  } from "$lib/db";
  import type { Space, LockedSpaceCandidate } from "$lib/db";
  import {
    getSpaceImageUrl,
    getSpaceInitial,
    getSpaceLabel,
  } from "$lib/utils/spaces";

  let loadedSpaces = $state<Space[]>([]);
  let lockedCandidates = $state<LockedSpaceCandidate[]>([]);
  let resolvedPassword = $state("");
  let query = $state("");
  const added = new SvelteSet<string>();
  let adding = $state<string | null>(null);
  let loadingResolve = $state(false);
  let resolveError = $state("");
  let statusMessage = $state("");
  let statusTone = $state<"neutral" | "success" | "error">("neutral");

  const isPasswordMode = $derived(query.startsWith("**"));
  const memoryId = $derived(page.data.memory?.id as string | undefined);

  const visibleUnlocked = $derived.by(() => {
    if (isPasswordMode) return [];
    const q = query.trim().toLowerCase();
    if (!q) return loadedSpaces;
    return loadedSpaces.filter(s => getSpaceLabel(s).toLowerCase().includes(q));
  });

  onMount(async () => {
    loadedSpaces = await listSpaces();
  });

  async function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && query) {
      query = "";
      e.preventDefault();
      return;
    }
    if (e.key === "Enter" && isPasswordMode) {
      const password = query.slice(2).trim();
      if (!password) return;
      loadingResolve = true;
      resolveError = "";
      try {
        const candidates = await resolveLockedSpacesByPassword(password);
        lockedCandidates = candidates;
        resolvedPassword = password;
        if (candidates.length === 0) {
          resolveError = "No locked space matches that password";
        }
      } catch (err) {
        resolveError =
          err instanceof Error ? err.message : "Couldn't check locked spaces";
      } finally {
        loadingResolve = false;
      }
    }
  }

  async function addToUnlocked(space: Space) {
    if (!memoryId || adding) return;
    adding = space.id;
    statusMessage = "";
    statusTone = "neutral";
    try {
      await addMemoriesToSpace(space.id, [memoryId]);
      added.add(space.id);
      statusMessage = `Added to ${getSpaceLabel(space)}`;
      statusTone = "success";
    } catch (err) {
      statusMessage =
        err instanceof Error
          ? err.message
          : `Couldn't add to ${getSpaceLabel(space)}`;
      statusTone = "error";
    } finally {
      adding = null;
    }
  }

  async function addToLocked(candidate: LockedSpaceCandidate) {
    if (!memoryId || adding) return;
    adding = candidate.id;
    statusMessage = "";
    statusTone = "neutral";
    resolveError = "";
    try {
      await addMemoriesToLockedSpace(
        candidate.id,
        [memoryId],
        resolvedPassword,
      );
      added.add(candidate.id);
      statusMessage = `Added to ${getSpaceLabel(candidate)}`;
      statusTone = "success";
      await invalidate("memories:list");
    } catch (err) {
      statusMessage =
        err instanceof Error
          ? err.message
          : `Couldn't add to ${getSpaceLabel(candidate)}`;
      statusTone = "error";
    } finally {
      adding = null;
    }
  }
</script>

<div class="flex h-full flex-col px-5 py-6">
  <h2 class="mb-4 text-sm font-semibold tracking-wide text-white/50 uppercase">
    Add to Space
  </h2>

  <!-- Search / password input -->
  <div
    class={[
      "mb-4 flex items-center gap-2 rounded-xl border px-3 transition-all",
      isPasswordMode && resolveError
        ? "border-red-500/40 bg-red-500/5 ring-1 ring-red-500/30"
        : isPasswordMode
          ? "border-white/8 bg-white/4 focus-within:border-(--nk-cyan)"
          : "border-white/8 bg-white/4",
    ]}
  >
    {#if isPasswordMode}
      <Icon icon={lock} class="size-4 shrink-0 text-(--nk-cyan)" />
    {:else}
      <svg
        class="size-4 shrink-0 text-white/30"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        aria-hidden="true"
      >
        <circle cx="11" cy="11" r="8" /><line
          x1="21"
          y1="21"
          x2="16.65"
          y2="16.65"
        />
      </svg>
    {/if}

    <input
      type={isPasswordMode ? "password" : "text"}
      bind:value={query}
      onkeydown={handleKeydown}
      placeholder={isPasswordMode
        ? "Space password…"
        : "Filter spaces… or type ** for locked"}
      disabled={loadingResolve}
      class="min-h-11 flex-1 bg-transparent text-sm text-white/80 placeholder-white/50 outline-none disabled:opacity-40"
    />

    {#if loadingResolve}
      <span class="animate-pulse text-xs text-white/50">…</span>
    {/if}
  </div>

  {#if resolveError}
    <p class="mb-2 text-xs text-red-300/90">{resolveError}</p>
  {/if}

  <!-- Space list -->
  <ul class="flex flex-col gap-1 overflow-y-auto">
    {#if isPasswordMode}
      {#each lockedCandidates as candidate (candidate.id)}
        {@const label = getSpaceLabel(candidate)}
        {@const isAdded = added.has(candidate.id)}
        {@const isAdding = adding === candidate.id}
        {@const imageUrl = getSpaceImageUrl(candidate)}
        {@const initial = getSpaceInitial(candidate)}
        <li>
          <button
            type="button"
            onclick={() => addToLocked(candidate)}
            disabled={isAdded || isAdding}
            class="group flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-all
              {isAdded
              ? 'cursor-default opacity-60'
              : 'hover:bg-white/5 active:bg-white/8'}"
          >
            {#if imageUrl}
              <img
                src={imageUrl}
                alt=""
                class="size-7 shrink-0 rounded-lg object-cover ring-1 ring-white/10"
              />
            {:else}
              <span
                class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-white/8 text-xs font-bold text-white/80 ring-1 ring-white/10"
              >
                {candidate.icon?.trim() || initial}
              </span>
            {/if}
            <span
              class="flex-1 truncate text-sm text-white/75 group-hover:text-white/95"
            >
              {label}
            </span>
            <span class="shrink-0 text-xs">
              <Icon icon={lock} class="size-3.5 text-(--nk-cyan)" />
            </span>
            <span class="shrink-0 text-xs text-white/50">
              {#if isAdded}
                <Icon icon={check} class="size-4 text-emerald-400" />
              {:else if isAdding}
                <span class="animate-pulse text-white/50">…</span>
              {/if}
            </span>
          </button>
        </li>
      {:else}
        <li class="py-8 text-center text-sm text-white/50">
          Enter password + press ↵
        </li>
      {/each}
    {:else}
      {#each visibleUnlocked as space (space.id)}
        {@const label = getSpaceLabel(space)}
        {@const isAdded = added.has(space.id)}
        {@const isAdding = adding === space.id}
        {@const imageUrl = getSpaceImageUrl(space)}
        {@const initial = getSpaceInitial(space)}
        <li>
          <button
            type="button"
            onclick={() => addToUnlocked(space)}
            disabled={isAdded || isAdding}
            class="group flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-all
              {isAdded
              ? 'cursor-default opacity-60'
              : 'hover:bg-white/5 active:bg-white/8'}"
          >
            {#if imageUrl}
              <img
                src={imageUrl}
                alt=""
                class="size-7 shrink-0 rounded-lg object-cover ring-1 ring-white/10"
              />
            {:else}
              <span
                class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-white/8 text-xs font-bold text-white/80 ring-1 ring-white/10"
              >
                {space.icon?.trim() || initial}
              </span>
            {/if}
            <span
              class="flex-1 truncate text-sm text-white/75 group-hover:text-white/95"
            >
              {label}
            </span>
            <span class="shrink-0 text-xs text-white/50">
              {#if isAdded}
                <Icon icon={check} class="size-4 text-emerald-400" />
              {:else if isAdding}
                <span class="animate-pulse text-white/50">…</span>
              {/if}
            </span>
          </button>
        </li>
      {:else}
        <li class="py-8 text-center text-sm text-white/50">
          No matching spaces
        </li>
      {/each}
    {/if}
  </ul>

  {#if statusMessage}
    <p
      class={[
        "mt-4 text-xs",
        statusTone === "success"
          ? "text-emerald-300/90"
          : statusTone === "error"
            ? "text-red-300/90"
            : "text-white/50",
      ]}
    >
      {statusMessage}
    </p>
  {/if}
</div>
