<script lang="ts">
  import { onMount, tick } from "svelte";
  import { page } from "$app/state";
  import { Icon } from "$components";
  import { arrowLeft } from "$icons";
  import { placeHref } from "$lib/settings/places";
  import { goBack } from "$lib/utils/navigationHistory";
  import { conflictStore, sessionSpaces } from "$runes";
  import {
    conflictCountLabel,
    lockedGroupLabel,
    protectedSpaceName,
  } from "$lib/sync/conflictView";
  import type { ConflictChoice } from "$commands";
  import type { OpenEntry } from "$lib/sync/conflictView";
  import ConflictCard from "./ConflictCard.svelte";
  import LockedConflicts from "./LockedConflicts.svelte";

  const CLOCK_REFRESH_MS = 30_000;
  let focusedMemory = $state<string | null>(null);

  let now = $state(Date.now());
  let emptyHeading = $state<HTMLElement>();
  let cards = $state<Record<string, { focusHeading: () => void }>>({});

  const lists = $derived(conflictStore.lists);
  const total = $derived(
    lists.open.length +
      lists.locked.reduce((sum, group) => sum + group.count, 0),
  );
  const ready = $derived(conflictStore.phase === "ready");
  const notice = $derived(conflictStore.notice);

  onMount(() => {
    const clock = setInterval(() => {
      now = Date.now();
    }, CLOCK_REFRESH_MS);
    let detach: (() => void) | undefined;
    void conflictStore.attach().then(stop => {
      detach = stop;
    });
    return () => {
      clearInterval(clock);
      detach?.();
      conflictStore.dismissNotice();
      void conflictStore.dispose();
    };
  });

  $effect(() => {
    conflictStore.reloadIfRelocked([...sessionSpaces.keys()]);
  });

  $effect(() => {
    const target = page.url.searchParams.get("memory");
    const entry = lists.open.find(item => item.memoryId === target);
    const card = entry ? cards[entry.conflictId] : undefined;
    if (target && card && focusedMemory !== target) {
      focusedMemory = target;
      void tick().then(() => card.focusHeading());
    }
  });

  async function choose(entry: OpenEntry, choice: ConflictChoice) {
    const index = lists.open.findIndex(
      other => other.conflictId === entry.conflictId,
    );
    await conflictStore.resolve(entry, choice);
    await tick();
    const next = lists.open[Math.min(index, lists.open.length - 1)];
    if (next) cards[next.conflictId]?.focusHeading();
    else emptyHeading?.focus();
  }
</script>

<div
  class="min-h-screen bg-zinc-950 p-4 pt-[calc(var(--app-safe-area-top)+var(--app-top-gap))] text-white/90 sm:p-6 sm:pt-[calc(var(--app-safe-area-top)+var(--app-top-gap-wide))]"
>
  <header class="mb-8 flex items-center gap-4">
    <button
      type="button"
      onclick={() => goBack(placeHref("devices"))}
      aria-label="Back"
      class="flex size-11 items-center justify-center rounded-lg transition-colors hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
    >
      <Icon icon={arrowLeft} class="size-6 text-(--nk-cyan)" />
    </button>
    <h1 class="text-xl font-semibold text-white">Sync conflicts</h1>
  </header>

  <main class="mx-auto max-w-4xl space-y-6">
    <p class="max-w-prose text-sm text-white/62">
      These were changed on two devices before they could sync. Pick the version
      to keep. Nothing is thrown away until you choose.
    </p>

    <div aria-live="polite" role="status" data-testid="conflict-notice">
      {#if notice}
        <div
          class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-(--nk-hairline) bg-(--nk-surface-raised) px-4 py-3 text-sm text-white"
        >
          <p>{notice.text}</p>
          <div class="flex items-center gap-3">
            {#if conflictStore.copyLink}
              <a
                href={conflictStore.copyLink.href}
                class="text-(--nk-cyan-soft) underline underline-offset-2 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
              >
                Open the new memory
              </a>
            {/if}
            <button
              type="button"
              onclick={() => conflictStore.dismissNotice()}
              class="rounded-lg px-2.5 py-1.5 text-xs text-white/62 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
            >
              Dismiss
            </button>
          </div>
        </div>
      {/if}
    </div>

    {#if conflictStore.phase === "loading"}
      <div class="flex items-center justify-center py-20">
        <div
          class="h-8 w-8 animate-spin rounded-full border-2 border-(--nk-cyan) border-t-transparent"
          role="status"
          aria-label="Loading conflicts"
        ></div>
      </div>
    {:else if conflictStore.phase === "failed"}
      <div
        class="rounded-xl border border-red-500/20 bg-red-500/5 p-4 text-sm text-red-300"
        role="alert"
      >
        <p>Conflicts could not be loaded: {conflictStore.loadError}</p>
        <button
          type="button"
          onclick={() => conflictStore.load()}
          class="mt-3 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs text-white/70 hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
        >
          Try again
        </button>
      </div>
    {:else if ready && total === 0}
      <section class="py-16 text-center" data-testid="conflicts-empty">
        <h2
          bind:this={emptyHeading}
          tabindex="-1"
          class="nk-title text-xl outline-none focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-(--nk-cyan)"
        >
          No conflicts
        </h2>
        <p class="mt-2 text-sm text-white/62">
          Your devices agree on everything they have shared.
        </p>
      </section>
    {:else}
      <p class="text-sm font-medium text-white" data-testid="conflict-count">
        {conflictCountLabel(total)}
      </p>

      {#each lists.open as entry (entry.conflictId)}
        {@const session = entry.spaceId
          ? conflictStore.sessions[entry.spaceId]
          : undefined}
        <ConflictCard
          bind:this={cards[entry.conflictId]}
          {entry}
          preview={conflictStore.previews[conflictStore.previewKey(entry)]}
          protectedName={entry.protected ? protectedSpaceName(session) : null}
          busy={conflictStore.busyConflict === entry.conflictId}
          frozen={conflictStore.busyConflict !== null}
          error={conflictStore.cardErrors[entry.conflictId] ?? null}
          {now}
          onchoose={choice => choose(entry, choice)}
          onlock={() => entry.spaceId && conflictStore.relock(entry.spaceId)}
        />
      {/each}

      {#each lists.locked as group, index (group.spaceId)}
        <LockedConflicts
          spaceId={group.spaceId}
          label={lockedGroupLabel(index, lists.locked.length)}
          count={group.count}
          unlock={conflictStore.unlocks[group.spaceId]}
          onunlock={password => conflictStore.unlock(group.spaceId, password)}
        />
      {/each}
    {/if}
  </main>
</div>
