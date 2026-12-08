<script lang="ts" module>
  import { SvelteSet } from "svelte/reactivity";

  /** Pairs the person chose to keep, hidden until the app restarts. */
  const keptThisSession = new SvelteSet<string>();
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    finishDuplicateReview,
    listDuplicates,
    mergeDuplicateMemories,
    mergeDuplicateSpaces,
    type DuplicateMemoryPair,
    type DuplicateReview,
    type DuplicateSpacePair,
  } from "$commands";
  import { applyTagBehaviours } from "$lib/db/tags";
  import { refreshMemoryViews } from "$lib/trash/actions";
  import { notice, syncStore } from "$runes";
  import { errorDetails } from "$lib/utils";
  import { formatDate } from "$lib/utils/formatDate";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";

  const KIND_TITLES: Record<DuplicateMemoryPair["kind"], string> = {
    file: "Same file",
    note: "Same note",
    link: "Same link",
  };

  const YEAR = { year: "always" } as const;

  let review = $state<DuplicateReview | null>(null);
  let busy = $state<string | null>(null);

  const memories = $derived(
    review?.memories.filter(pair => !keptThisSession.has(pair.other.id)) ?? [],
  );
  const spaces = $derived(
    review?.spaces.filter(pair => !keptThisSession.has(pair.other.id)) ?? [],
  );

  onMount(() => {
    void load();
    const unlisteners = ["sync:first-merge", "sync:applied"].map(event =>
      listen(event, () => void load()),
    );
    return () => unlisteners.forEach(stop => void stop.then(fn => fn()));
  });

  async function load() {
    try {
      review = await listDuplicates();
    } catch {
      review = null;
    }
  }

  function deviceName(originDevice: string | null): string | null {
    const device = syncStore.devices.find(d => d.devicePubHex === originDevice);
    if (!device) return null;
    return device.isCurrent ? "this device" : device.deviceName;
  }

  /** Same-day copies also get their time, so the two lines never read alike. */
  function savedLines(pair: DuplicateMemoryPair): [string, string] {
    const { keep, other } = pair;
    const sameDay =
      formatDate(keep.createdAt, YEAR) === formatDate(other.createdAt, YEAR);
    const format = sameDay ? formatDateTime : formatDate;
    return [keep, other].map(copy => {
      const device = deviceName(copy.originDevice);
      const saved = `Saved ${format(copy.createdAt, YEAR)}`;
      return device ? `${saved} on ${device}` : saved;
    }) as [string, string];
  }

  function spaceLine(count: number, originDevice: string | null): string {
    const size =
      count === 0 ? "Empty" : count === 1 ? "1 memory" : `${count} memories`;
    const device = deviceName(originDevice);
    return device ? `${size}, made on ${device}` : size;
  }

  function keepBoth(otherId: string) {
    keptThisSession.add(otherId);
    if (memories.length === 0 && spaces.length === 0) void done();
  }

  async function mergeMemories(pair: DuplicateMemoryPair) {
    busy = pair.other.id;
    try {
      const gained = await mergeDuplicateMemories(pair.keep.id, pair.other.id);
      await applyTagBehaviours(pair.keep.id, gained);
      notice.silent("Merged", "The other copy is in Trash for 30 days.");
      await Promise.all([load(), refreshMemoryViews()]);
    } catch (e) {
      notice.error("Couldn't merge", errorDetails(e));
    } finally {
      busy = null;
    }
  }

  async function mergeSpaces(pair: DuplicateSpacePair) {
    busy = pair.other.id;
    try {
      await mergeDuplicateSpaces(pair.keep.id, pair.other.id);
      notice.silent(`Spaces merged into ${pair.keep.name}`);
      await Promise.all([load(), refreshMemoryViews()]);
    } catch (e) {
      notice.error("Couldn't merge the Spaces", errorDetails(e));
    } finally {
      busy = null;
    }
  }

  async function done() {
    try {
      await finishDuplicateReview();
      review = null;
    } catch (e) {
      notice.error("Couldn't close the review", errorDetails(e));
    }
  }
</script>

{#if review?.pending && (memories.length > 0 || spaces.length > 0)}
  <div id="duplicates" class="mb-8 scroll-mt-24" data-testid="duplicate-review">
    <Group
      title="Possible duplicates"
      note="Your libraries now hold the same things twice. Merging keeps the older copy with the tags and Spaces of both, and moves the newer one to Trash."
    >
      {#each memories as pair (pair.other.id)}
        {@const sameLabel = pair.keep.label === pair.other.label}
        {@const [keepSaved, otherSaved] = savedLines(pair)}
        <div class="py-3" data-kind={pair.kind}>
          <p class="nk-label font-sans">{KIND_TITLES[pair.kind]}</p>
          {#if sameLabel}
            {@render label(pair.keep.label)}
          {/if}
          <dl class="copies">
            <dt class="nk-meta">Stays</dt>
            <dd>
              {#if !sameLabel}{@render label(pair.keep.label)}{/if}
              <p class="nk-meta">{keepSaved}</p>
            </dd>
            <dt class="nk-meta">To Trash</dt>
            <dd>
              {#if !sameLabel}{@render label(pair.other.label)}{/if}
              <p class="nk-meta">{otherSaved}</p>
            </dd>
          </dl>
          <div class="mt-2 flex gap-1">
            <Btn disabled={busy !== null} onclick={() => mergeMemories(pair)}>
              Merge
            </Btn>
            <Btn kind="quiet" onclick={() => keepBoth(pair.other.id)}>
              Keep both
            </Btn>
          </div>
        </div>
      {/each}
      {#each spaces as pair (pair.other.id)}
        <div class="py-3" data-kind="space">
          <p class="nk-label font-sans">Same Space name</p>
          {@render label(pair.keep.name)}
          <dl class="copies">
            <dt class="nk-meta">Stays</dt>
            <dd class="nk-meta">
              {spaceLine(pair.keep.memoryCount, pair.keep.originDevice)}
            </dd>
            <dt class="nk-meta">Merged in</dt>
            <dd class="nk-meta">
              {spaceLine(pair.other.memoryCount, pair.other.originDevice)}
            </dd>
          </dl>
          <div class="mt-2 flex gap-1">
            <Btn disabled={busy !== null} onclick={() => mergeSpaces(pair)}>
              Merge
            </Btn>
            <Btn kind="quiet" onclick={() => keepBoth(pair.other.id)}>
              Keep both
            </Btn>
          </div>
        </div>
      {/each}
      <div class="py-3">
        <Btn kind="quiet" onclick={done}>Done reviewing</Btn>
      </div>
    </Group>
  </div>
{/if}

{#snippet label(text: string)}
  <p class="label mt-1 text-[0.9rem] text-white/90">{text || "Untitled"}</p>
{/snippet}

<style>
  .copies {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    column-gap: 0.75rem;
    row-gap: 0.375rem;
    margin-top: 0.5rem;
  }

  .label {
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
</style>
