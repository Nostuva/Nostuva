<script lang="ts">
  import { onMount } from "svelte";
  import { invalidate } from "$app/navigation";
  import { Icon } from "$components";
  import { arrowLeft } from "$icons";
  import { conflictStore, sessionSpaces } from "$runes";
  import { notice } from "$lib/runes/activity.svelte";
  import { protectedSpaceName } from "$lib/sync/conflictView";
  import { backClickHandler } from "$lib/utils";
  import type { ConflictChoice } from "$commands";
  import ConflictCard from "../../../sync/conflicts/ConflictCard.svelte";

  let {
    spaceId,
    memoryId,
    epoch,
  }: { spaceId: string; memoryId: string; epoch: number } = $props();

  const CLOCK_REFRESH_MS = 30_000;
  let now = $state(Date.now());

  const backHref = $derived(`/vault/${spaceId}`);
  const authorized = $derived(sessionSpaces.has(spaceId));
  const session = $derived(
    authorized ? conflictStore.sessions[spaceId] : undefined,
  );
  const entry = $derived(
    session?.epoch === epoch
      ? conflictStore.lists.open.find(
          open => open.spaceId === spaceId && open.memoryId === memoryId,
        )
      : undefined,
  );
  const settled = $derived(authorized && session?.epoch === epoch && !entry);

  let listening = true;
  let detach: (() => void) | undefined;

  function stopListening() {
    listening = false;
    detach?.();
    detach = undefined;
    conflictStore.forget();
  }

  onMount(() => {
    const clock = setInterval(() => (now = Date.now()), CLOCK_REFRESH_MS);
    void conflictStore.attach().then(stop => {
      if (listening) detach = stop;
      else stop();
    });
    return () => {
      clearInterval(clock);
      stopListening();
    };
  });

  $effect.pre(() => {
    if (!authorized) stopListening();
  });

  $effect(() => {
    if (settled) void invalidate(`vault:memory:${memoryId}`);
  });

  async function choose(choice: ConflictChoice) {
    if (!entry) return;
    await conflictStore.resolve(entry, choice);
    if (!sessionSpaces.has(spaceId)) return;
    const outcome = conflictStore.notice;
    if (outcome) notice.silent(outcome.text);
    await invalidate(`vault:memory:${memoryId}`);
  }
</script>

<section
  class="relative z-10 mx-auto min-h-screen max-w-3xl px-4 pt-[var(--app-safe-area-top)] pb-16"
  data-testid="protected-conflict"
>
  <header class="pt-[var(--app-top-gap)] pb-4">
    <a
      href={backHref}
      data-back-control
      onclick={backClickHandler(backHref)}
      class="inline-flex min-h-11 items-center gap-2 text-white/50 transition-colors hover:text-white/80"
    >
      <span
        class="flex size-8 items-center justify-center rounded-full border border-white/6 bg-white/3"
      >
        <Icon icon={arrowLeft} class="size-4" />
      </span>
      <span class="text-sm font-medium">Back</span>
    </a>
  </header>

  <p class="mb-6 max-w-prose text-sm text-white/62">
    This memory was changed on two devices before they could sync. Pick the
    version to keep. Nothing is thrown away until you choose.
  </p>

  {#if !authorized}
    <p class="text-sm text-white/50" role="status">This space is locked.</p>
  {:else if entry && session}
    <ConflictCard
      {entry}
      preview={conflictStore.previews[conflictStore.previewKey(entry)]}
      protectedName={protectedSpaceName(session)}
      busy={conflictStore.busyConflict === entry.conflictId}
      frozen={conflictStore.busyConflict !== null}
      error={conflictStore.cardErrors[entry.conflictId] ?? null}
      {now}
      onchoose={choose}
      onlock={() => conflictStore.relock(spaceId)}
    />
  {:else if conflictStore.phase === "failed"}
    <p class="text-sm text-white/62" role="alert">
      The two versions couldn't be loaded.
    </p>
  {:else}
    <p class="text-sm text-white/50" role="status">
      {settled ? "The versions agree again." : "Loading the two versions…"}
    </p>
  {/if}
</section>
