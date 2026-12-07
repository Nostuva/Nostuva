<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { untrack } from "svelte";
  import { linkRevision } from "$lib/links/changes.svelte";
  import { invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import TagManager from "$lib/components/TagManager.svelte";
  import SystemTagUI from "$lib/components/SystemTagUI.svelte";
  import type { MemoryDetailProps } from "$lib/types";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import { memoryStore } from "$lib/memoryStore";
  import type { LinkMemory } from "$lib/types/links";
  import { rebaseLinkDraft } from "$lib/links/draft";
  import LinkCapture from "./LinkCapture.svelte";
  import LinkGlow from "../links/LinkGlow.svelte";
  import { linkView } from "$lib/links/view";
  import { platformSupportsCapture } from "$lib/links/captureState";
  import { attachmentUrl } from "$lib/utils/attachmentUrl";
  import { type as getOsType } from "@tauri-apps/plugin-os";

  let { memory, tags, tagMetas, todoMeta }: MemoryDetailProps = $props();

  let linkMemory = $state<LinkMemory | null>(null);
  let baseline = $state<LinkMemory | null>(null);
  let url = $state("");
  let title = $state("");
  let description = $state("");
  let saving = $state(false);
  let requesting = $state(false);
  let failure = $state<string>();
  let changedDetails = $state(false);
  let viewGeneration = 0;
  const store = memoryStore();
  const captureSupported =
    platformSupportsCapture(getOsType()) && store.allows("linkScreenshots");
  let canFetchDetails = $state(false);
  let fetching = $state(false);
  let fetchMessage = $state("");

  $effect(() => {
    let active = true;
    void store.links.canFetchDetails().then(
      supported => {
        if (active) canFetchDetails = supported;
      },
      () => {},
    );
    return () => {
      active = false;
    };
  });
  const view = $derived(linkView(memory, linkMemory, tags, captureSupported));

  const dirty = $derived(
    baseline !== null &&
      (url !== baseline.sourceUrl ||
        title !== (baseline.title ?? "") ||
        description !== (baseline.description ?? "")),
  );

  function sourceFor(contentHash: string) {
    const attachment = memory.attachments?.find(
      image => image.content_hash === contentHash,
    );
    return attachment ? attachmentUrl(attachment.id) : undefined;
  }

  function accept(link: LinkMemory) {
    linkMemory = link;
    baseline = link;
    url = link.sourceUrl;
    title = link.title ?? "";
    description = link.description ?? "";
    changedDetails = false;
  }

  function receive(link: LinkMemory) {
    if (!baseline || baseline.memoryId !== link.memoryId || !dirty) {
      accept(link);
      return;
    }
    const draft = rebaseLinkDraft(baseline, { url, title, description }, link);
    changedDetails ||=
      baseline.sourceUrl !== link.sourceUrl ||
      baseline.title !== link.title ||
      baseline.description !== link.description;
    linkMemory = link;
    baseline = link;
    ({ url, title, description } = draft);
  }

  function isCurrent(id: string, generation: number) {
    return (
      memory.id === id &&
      baseline?.memoryId === id &&
      viewGeneration === generation
    );
  }

  $effect(() => {
    const current = memory;
    linkRevision(current.id);
    untrack(() => {
      if (baseline?.memoryId !== current.id) {
        viewGeneration += 1;
        linkMemory = null;
        baseline = null;
        url = current.source_url ?? "";
        title = current.title ?? "";
        description = current.description ?? "";
        failure = undefined;
        changedDetails = false;
        saving = false;
        requesting = false;
        fetching = false;
        fetchMessage = "";
      }
    });
    let active = true;
    store.links.read(current.id).then(
      link => {
        if (!active) return;
        receive(link);
      },
      reason => {
        if (!active) return;
        // A link promoted to its downloaded file is reloaded as that memory.
        if (baseline && String(reason).includes("Link not found")) return;
        failure =
          "Page details could not be loaded. Reopen this link to try again.";
        void logError(
          store.sealed
            ? "Protected link failed to load"
            : `Link detail load failed for ${current.id}: ${reason}`,
        );
      },
    );
    return () => {
      active = false;
    };
  });

  async function handleSave() {
    if (!baseline || saving) return;
    const id = memory.id;
    const generation = viewGeneration;
    const expected = baseline;
    saving = true;
    failure = undefined;
    try {
      const result = await store.links.update({
        memoryId: id,
        expectedSourceUrl: expected.sourceUrl,
        expectedTitle: expected.title,
        expectedDescription: expected.description,
        url,
        title: title || null,
        description: description || null,
      });
      if (isCurrent(id, generation)) accept(result);
      if (!store.sealed)
        await Promise.all([
          invalidate("memories:list"),
          invalidate(`memory:${id}`),
        ]);
    } catch (reason) {
      if (!isCurrent(id, generation)) return;
      const latest = await store.links.read(id).catch(() => null);
      if (!isCurrent(id, generation)) return;
      if (
        latest &&
        (latest.sourceUrl !== expected.sourceUrl ||
          latest.title !== expected.title ||
          latest.description !== expected.description)
      ) {
        receive(latest);
        failure =
          "Page details changed. Your edits were kept; review them and save again.";
      } else {
        failure =
          "The link could not be saved. Your edits are still here; check the address and try again.";
      }
      void logError(
        store.sealed
          ? "Protected link save failed"
          : `Link detail save failed for ${id}: ${reason}`,
      );
    } finally {
      if (isCurrent(id, generation)) saving = false;
    }
  }

  async function capture() {
    if (requesting || saving || dirty) return;
    const id = memory.id;
    const generation = viewGeneration;
    requesting = true;
    failure = undefined;
    try {
      const result = await store.links.capture(id);
      if (isCurrent(id, generation)) linkMemory = result;
    } catch (reason) {
      if (!isCurrent(id, generation)) return;
      failure = "Capture could not be requested. Try again.";
      void logError(
        store.sealed
          ? "Protected link capture failed"
          : `Link capture request failed for ${id}: ${reason}`,
      );
    } finally {
      if (isCurrent(id, generation)) requesting = false;
    }
  }

  async function fetchDetails() {
    if (fetching || saving || dirty) return;
    const id = memory.id;
    const generation = viewGeneration;
    fetching = true;
    fetchMessage = "";
    try {
      const message = (await store.links.fetchDetails(id)) ?? "";
      if (isCurrent(id, generation)) fetchMessage = message;
    } finally {
      if (isCurrent(id, generation)) fetching = false;
    }
  }
  const spelling = store.allows("systemSpelling");
</script>

<div
  class="grid min-h-0 w-full min-w-0 flex-1 grid-cols-1 gap-6 overflow-y-auto lg:grid-cols-[minmax(0,1fr)_320px]"
>
  <div class="space-y-4">
    <LinkGlow link={view}>
      {#snippet captures()}
        {#if linkMemory}
          <LinkCapture
            link={linkMemory}
            {captureSupported}
            busy={requesting}
            {saving}
            hasEdits={dirty}
            {failure}
            onCapture={capture}
            {sourceFor}
          />
          {#if canFetchDetails}
            <button
              type="button"
              onclick={fetchDetails}
              disabled={fetching || saving || dirty}
              aria-busy={fetching}
              class="min-h-11 rounded-full border border-white/15 px-4 py-1.5 text-sm text-white/80 hover:bg-white/6 disabled:opacity-40"
              >{fetching
                ? "Fetching page details…"
                : "Fetch page details"}</button
            >
            {#if fetchMessage}<p role="status" class="text-sm text-white/70">
                {fetchMessage}
              </p>{/if}
          {/if}
        {:else if failure}<p role="alert">{failure}</p>
        {:else}<p role="status">Loading page details…</p>{/if}
      {/snippet}
    </LinkGlow>
    <details class="rounded-2xl border border-white/5 bg-(--nk-surface) p-6">
      <summary class="cursor-pointer text-sm text-white/80">Edit link</summary>
      <div class="mt-4 space-y-4">
        <div class="mb-4">
          <label
            for="link-url"
            class="mb-2 block text-sm font-medium text-white">Address</label
          >
          <input
            spellcheck={spelling ? undefined : false}
            {@attach sealedText(!spelling)}
            id="link-url"
            type="url"
            bind:value={url}
            disabled={!baseline || saving}
            class="w-full rounded-xl border border-white/10 bg-black/20 px-4 py-3 text-white"
          />
        </div>
        <div class="mb-4">
          <label for="title" class="mb-2 block text-sm font-medium text-white"
            >Title</label
          >
          <input
            spellcheck={spelling ? undefined : false}
            {@attach sealedText(!spelling)}
            id="title"
            type="text"
            bind:value={title}
            disabled={!baseline || saving}
            placeholder="Add a title…"
            class="w-full rounded-xl border border-white/10 bg-black/20 px-4 py-3 text-white placeholder-white/50 transition-colors focus:border-(--nk-cyan)/50 focus:outline-none"
          />
        </div>
        <div class="mb-6">
          <label
            for="description"
            class="mb-2 block text-sm font-medium text-white">Description</label
          >
          <textarea
            spellcheck={spelling ? undefined : false}
            {@attach sealedText(!spelling)}
            id="description"
            bind:value={description}
            disabled={!baseline || saving}
            placeholder="Add a description…"
            rows="4"
            class="w-full resize-none rounded-xl border border-white/10 bg-black/20 px-4 py-3 text-white placeholder-white/50 transition-colors focus:border-(--nk-cyan)/50 focus:outline-none"
          ></textarea>
        </div>
        <button
          onclick={handleSave}
          disabled={saving || !dirty}
          class="min-h-11 rounded-xl bg-(--nk-cyan) px-5 py-2 text-sm font-medium text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) disabled:opacity-50"
        >
          {saving ? "Saving…" : "Save changes"}
        </button>
        {#if dirty && linkMemory}
          <button
            type="button"
            onclick={() => linkMemory && accept(linkMemory)}
            disabled={saving}
            class="min-h-11 px-4 py-2 text-sm text-white/70"
            >Discard edits</button
          >
        {/if}
        {#if changedDetails}
          <p role="status" class="mt-3 text-sm text-white/70">
            Page details changed. Your edits were kept.
          </p>
        {/if}
      </div>
    </details>
  </div>
  <div class="space-y-4">
    {#if tags.includes("todo") || tags.includes("reminder")}
      <SystemTagUI memoryId={memory.id} {tags} {todoMeta} />
    {/if}
    <div class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4">
      <h3 class="mb-3 text-sm font-medium text-white">Tags</h3>
      <TagManager memoryId={memory.id} {tags} {tagMetas} canEnrich={false} />
    </div>
    <div
      class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4 text-xs text-white/50"
    >
      <div class="space-y-2">
        <div class="flex justify-between">
          <span>Created</span>
          <span>{formatDateTime(memory.created_at, { year: "always" })}</span>
        </div>
        <div class="flex justify-between">
          <span>Updated</span>
          <span>{formatDateTime(memory.updated_at, { year: "always" })}</span>
        </div>
      </div>
    </div>
  </div>
</div>
