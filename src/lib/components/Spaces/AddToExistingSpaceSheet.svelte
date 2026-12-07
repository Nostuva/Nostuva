<script lang="ts">
  import { onMount } from "svelte";
  import { lock } from "$icons";
  import Icon from "$lib/components/Icon.svelte";
  import {
    spaceStore,
    type SpaceDestination,
  } from "$lib/memoryStore/spaceStore";
  import { notice } from "$lib/runes/activity.svelte";
  import { holdWindowStill } from "$lib/runes/keyboardInset.svelte";
  import {
    interceptPasswordInsertion,
    passwordMask,
    readPasswordInput,
    syncPasswordInput,
    type PasswordInputEdit,
  } from "$lib/utils/passwordInput";
  import { getSpaceImageUrl, getSpaceLabel } from "$lib/utils/spaces";
  import SpaceGlyph from "./SpaceGlyph.svelte";

  let {
    memoryIds,
    beforePlace,
    onSuccess,
  }: {
    memoryIds: string[];
    beforePlace?: () => Promise<unknown>;
    onSuccess: () => void;
  } = $props();

  const store = spaceStore();
  let destinations = $state<SpaceDestination[]>([]);
  let locked = $state<SpaceDestination[]>([]);
  let query = $state("");
  let password = "";
  let busy = $state(false);
  let failure = $state("");
  let pending = $state<SpaceDestination>();
  let checked = $state(false);
  let active = true;
  const passwordMode = $derived(query.startsWith("**"));
  const draft = $derived(passwordMode ? query : "");
  const inputValue = $derived(passwordMode ? passwordMask(draft) : query);
  const visible = $derived(
    passwordMode
      ? locked
      : destinations.filter(space =>
          getSpaceLabel(space)
            .toLowerCase()
            .includes(query.trim().toLowerCase()),
        ),
  );

  onMount(() => {
    const releaseWindow = holdWindowStill();
    void store
      .destinations()
      .then(items => {
        if (active) destinations = items;
      })
      .catch(() => {
        if (active) failure = "Couldn't load spaces";
      });
    return () => {
      releaseWindow();
      active = false;
      password = "";
    };
  });

  async function findLocked(event: SubmitEvent) {
    event.preventDefault();
    const attempted = query.slice(2).trim();
    if (!passwordMode || !attempted || busy) return;
    busy = true;
    failure = "";
    try {
      const items = await store.lockedDestinations(attempted);
      if (!active) return;
      locked = items;
      password = attempted;
      checked = true;
    } catch {
      failure = "Couldn't check locked spaces. Try again.";
    } finally {
      busy = false;
    }
  }

  async function place(target: SpaceDestination) {
    if (busy || !memoryIds.length) return;
    busy = true;
    failure = "";
    try {
      const ids = [...memoryIds];
      const proof = password || undefined;
      if (beforePlace) await beforePlace();
      if (!active) return;
      await store.place(target, ids, proof);
      if (!store.sealed) notice.silent("Added to space");
      else if (target.kind === "locked")
        notice.silent("Moved to another protected space");
      onSuccess();
    } catch {
      failure = store.sealed
        ? "Couldn't move these memories. Try again."
        : "Couldn't add to the space. Try again.";
    } finally {
      busy = false;
    }
  }

  function choose(target: SpaceDestination) {
    if (
      store.sealed &&
      (target.kind === "plain" || target.kind === "library")
    ) {
      pending = target;
    } else void place(target);
  }

  function clearCandidates() {
    locked = [];
    checked = false;
    password = "";
    failure = "";
  }

  function applyInput(input: HTMLInputElement, edit: PasswordInputEdit) {
    const previousDraft = draft;
    query = previousDraft && !edit.text.startsWith("**") ? "" : edit.text;
    clearCandidates();
    syncPasswordInput(input, edit, previousDraft, draft, inputValue);
  }

  function onInput(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    applyInput(
      input,
      readPasswordInput(input, draft, (event as InputEvent).data),
    );
  }

  function onPasswordInsertion(event: InputEvent | ClipboardEvent) {
    const edit = interceptPasswordInsertion(event, draft, text =>
      text.startsWith("**"),
    );
    if (edit) applyInput(event.currentTarget as HTMLInputElement, edit);
  }
</script>

<div class="flex h-full flex-col px-5 py-6">
  <h2 class="mb-4 text-sm font-semibold text-white/80">
    {store.sealed ? "Move to space" : "Add to space"}
  </h2>

  {#if pending}
    <p class="mb-4 text-sm text-white/70">
      Move {memoryIds.length === 1
        ? "this memory"
        : `these ${memoryIds.length} memories`} to {getSpaceLabel(pending)}? The
      moved content will be readable outside this protected space.
    </p>
    <div class="flex gap-2">
      <button
        type="button"
        class="nk-action min-h-11 px-3"
        disabled={busy}
        onclick={() => (pending = undefined)}>Back</button
      >
      <button
        type="button"
        class="nk-action min-h-11 px-3"
        disabled={busy}
        onclick={() => pending && void place(pending)}
        >{busy ? "Moving…" : "Move out of protection"}</button
      >
    </div>
  {:else}
    <form
      class="mb-4 flex items-center rounded-xl border border-white/8 bg-white/4 px-3"
      onsubmit={findLocked}
    >
      <input
        type={passwordMode ? "password" : "text"}
        value={inputValue}
        onbeforeinput={onPasswordInsertion}
        oninput={onInput}
        onpaste={onPasswordInsertion}
        onkeydown={event => {
          if (event.key !== "Escape" || !query || busy) return;
          event.preventDefault();
          query = "";
          clearCandidates();
        }}
        aria-label={passwordMode ? "Space password" : "Filter spaces"}
        placeholder={passwordMode
          ? "Space password…"
          : "Filter spaces… or type ** for locked"}
        disabled={busy}
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        class="min-h-11 w-full bg-transparent text-sm text-white/80 placeholder-white/50 outline-none"
      />
      {#if passwordMode}
        <button type="submit" class="nk-action min-h-11 px-2" disabled={busy}
          >{busy ? "Checking…" : "Find"}</button
        >
      {/if}
    </form>

    <ul class="flex flex-col gap-1 overflow-y-auto">
      {#each visible as space (`${space.kind}:${space.id}`)}
        {@const image = getSpaceImageUrl(space)}
        <li>
          <button
            type="button"
            onclick={() => choose(space)}
            disabled={busy}
            class="flex min-h-11 w-full items-center gap-3 rounded-xl px-3 text-left text-sm text-white/80 hover:bg-white/5 disabled:opacity-50"
          >
            {#if image}
              <img
                src={image}
                alt=""
                class="size-7 shrink-0 rounded-lg object-cover"
              />
            {:else}
              <SpaceGlyph {space} />
            {/if}
            <span class="flex-1 truncate">{getSpaceLabel(space)}</span>
            {#if space.kind === "locked" || space.kind === "unlocked"}
              <Icon icon={lock} class="size-3 text-(--nk-cyan)" />
            {/if}
          </button>
        </li>
      {:else}
        <li class="py-6 text-center text-sm text-white/60">
          {passwordMode && !checked
            ? "Enter a password to find protected spaces"
            : "No matching spaces"}
        </li>
      {/each}
    </ul>
  {/if}
  {#if failure}<p role="alert" class="mt-3 text-xs text-red-200">
      {failure}
    </p>{/if}
</div>
