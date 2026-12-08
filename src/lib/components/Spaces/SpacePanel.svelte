<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { goto, invalidate } from "$app/navigation";
  import { error as logError } from "@tauri-apps/plugin-log";
  import Switch from "$lib/components/Switch.svelte";
  import QueryTokens from "$lib/components/Shell/QueryTokens.svelte";
  import { setSpaceDashboardVisibility } from "$lib/commands/spaces";
  import { deleteSyncSnapshots, listSyncSnapshots } from "$lib/commands/sync";
  import {
    deleteSpace,
    lockSpace,
    setLockedTags,
    type SpaceDetail,
  } from "$lib/db";
  import {
    spaceStore,
    type SpaceProfileEdit,
  } from "$lib/memoryStore/spaceStore";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { spaceBackdrop, type SpaceBackdrop } from "$lib/spaces/backdrops";
  import { savedSpaceQuery } from "$lib/spaces/query";
  import { protectedDeleteSummary } from "$lib/spaces/deleteSummary";
  import { getSpaceLabel } from "$lib/utils/spaces";
  import type { DeletePreview } from "$lib/commands/protectedSpaces";
  import { spaceGlyph } from "$lib/utils/spaces";
  import { tagKey } from "$lib/utils/tagName";
  import { forgetMemoryList } from "$lib/utils/memoryListContext";
  import { handledProtectedFilePick } from "$lib/utils/androidDocuments";
  import { registerProtectedFlush } from "$lib/utils/protectedFlush";
  import SceneTiles from "./SceneTiles.svelte";
  import SpaceIconPicker from "./SpaceIconPicker.svelte";

  let {
    open,
    space,
    allTags,
    covers,
    onclose,
  }: {
    open: boolean;
    space: SpaceDetail;
    allTags: string[];
    covers: string[];
    onclose: () => void;
  } = $props();

  const store = spaceStore();

  const NAME_SAVE_DELAY_MS = 700;
  const SAVED_FLAG_MS = 1600;

  let nameDraft = $state("");
  let nameFocused = $state(false);
  let iconOpen = $state(false);
  let passwordOpen = $state(false);
  let password = $state("");
  let confirm = $state("");
  let conflicts = $state<{ memory_id: string; title: string }[]>([]);
  let protecting = $state(false);
  let passwordFailure = $state("");
  let confirmDelete = $state(false);
  let deletion = $state<DeletePreview | null>(null);
  let deletePassword = $state("");
  let deleteFailure = $state("");
  let deleting = $state(false);
  let busy = $state(false);
  let visibilityBusy = $state(false);
  let failure = $state("");
  let savedKey = $state("");
  let done = $state<HTMLButtonElement>();
  let iconButton = $state<HTMLButtonElement>();
  let passwordField = $state<HTMLInputElement>();
  let coverInput = $state<HTMLInputElement>();
  let body = $state<HTMLElement>();
  let iconBlock = $state<HTMLElement>();
  let passwordForm = $state<HTMLFormElement>();
  let nameTimer: ReturnType<typeof setTimeout> | undefined;
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  let active = true;
  let nameDirty = false;
  let nameWrite = Promise.resolve(true);
  let sceneWrite = Promise.resolve();
  let selectedScene = $state<SpaceBackdrop>();
  const hidden = new SvelteMap<string, string>();
  const REVEAL_MARGIN = 12;

  const icon = $derived(space.icon?.trim() ?? "");
  const scene = $derived(selectedScene ?? spaceBackdrop(space.backdrop));
  const query = $derived(savedSpaceQuery(space.query_string));
  const queryHref = $derived(
    store.sealed
      ? `/vault/${space.id}?edit=search`
      : `/spaces/${space.slug}?edit=search`,
  );

  onDestroy(() => {
    active = false;
    clearTimeout(nameTimer);
    clearTimeout(savedTimer);
  });
  onMount(() =>
    store.sealed
      ? registerProtectedFlush(space.id, () => saveName(false))
      : undefined,
  );

  useLayer(
    "sheet",
    () => open,
    () => onclose(),
  );

  $effect(() => {
    const current = space.name ?? "";
    if (!untrack(() => nameFocused)) nameDraft = current;
  });

  $effect(() => {
    hidden.clear();
    for (const tag of space.locked_tags) hidden.set(tagKey(tag), tag);
  });

  $effect(() => {
    if (open) {
      void tick().then(() => done?.focus({ preventScroll: true }));
    } else {
      iconOpen = false;
      passwordOpen = false;
      confirmDelete = false;
      password = "";
      confirm = "";
      passwordFailure = "";
      conflicts = [];
    }
  });

  const opened = $derived(
    passwordOpen ? passwordForm : iconOpen ? iconBlock : undefined,
  );

  function keepInView(element: Element) {
    if (!body) return;
    const frame = body.getBoundingClientRect();
    const box = element.getBoundingClientRect();
    const above = frame.top + REVEAL_MARGIN - box.top;
    const below = box.bottom - (frame.bottom - REVEAL_MARGIN);
    if (above > 0) body.scrollTop -= above;
    else if (below > 0) body.scrollTop += Math.min(below, -above);
  }

  function revealOpened() {
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (opened) keepInView(opened);
        const active = document.activeElement;
        if (active && body?.contains(active)) keepInView(active);
      }),
    );
  }

  $effect(() => {
    void keyboardInset.height;
    if (opened) revealOpened();
  });

  function flash(key: string) {
    if (!active) return;
    savedKey = key;
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (savedKey = ""), SAVED_FLAG_MS);
  }

  async function refresh() {
    await Promise.all([invalidate("space:detail"), invalidate("spaces:list")]);
  }

  function logPanelError(error: unknown) {
    if (!store.sealed) void logError(String(error));
  }

  function pickScene(next: SpaceBackdrop) {
    if (next === scene) return;
    selectedScene = next;
    const writing = sceneWrite.then(async () => {
      await saveProfile(
        { backdrop: next },
        "scene",
        "Couldn't change the scene. Try again.",
      );
      if (sceneWrite === writing) selectedScene = undefined;
    });
    sceneWrite = writing;
  }

  function saveName(refreshProfile = true): Promise<boolean> {
    clearTimeout(nameTimer);
    if (!nameDirty) return nameWrite;
    nameDirty = false;
    const next = nameDraft.trim();
    const write = nameWrite.then(() =>
      saveProfile({ name: next }, "name", "Couldn't rename this space", false),
    );
    nameWrite = write;
    if (refreshProfile)
      void write.then(saved =>
        saved && active ? store.refreshProfile().catch(() => {}) : undefined,
      );
    return write;
  }

  function queueName() {
    nameDirty = true;
    clearTimeout(nameTimer);
    nameTimer = setTimeout(() => void saveName(), NAME_SAVE_DELAY_MS);
  }

  async function saveProfile(
    edit: SpaceProfileEdit,
    key: string,
    fallbackMessage: string,
    refreshProfile = true,
  ): Promise<boolean> {
    failure = "";
    try {
      if (!(await store.patchProfile(space.id, edit))) return false;
      flash(key);
      if (refreshProfile && active) await store.refreshProfile();
      return true;
    } catch (e) {
      logPanelError(e);
      failure =
        !store.sealed && e instanceof Error ? e.message : fallbackMessage;
      return false;
    }
  }

  function pickIcon(next: string) {
    void saveProfile({ icon: next }, "name", "Couldn't update this space");
  }

  function chooseCover(attachmentId: string) {
    if (attachmentId === space.image_attachment_id) return;
    void saveProfile(
      { cover: attachmentId },
      "cover",
      "Couldn't add the image",
    );
  }

  function removeCover() {
    if (!space.image_attachment_id) return;
    void saveProfile({ cover: null }, "cover", "Couldn't remove the image");
  }

  async function onCoverFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file || (store.sealed && handledProtectedFilePick(file))) return;
    busy = true;
    try {
      await saveProfile({ cover: file }, "cover", "Couldn't add the image");
    } finally {
      busy = false;
      input.value = "";
    }
  }

  async function toggleDashboardVisibility() {
    if (!store.allows("dashboardVisibility")) return;
    if (visibilityBusy) return;
    visibilityBusy = true;
    failure = "";
    try {
      await setSpaceDashboardVisibility(space.id, !space.hide_from_dashboard);
      await Promise.all([refresh(), invalidate("memories:list")]);
      flash("dashboard");
    } catch (e) {
      logPanelError(
        `Couldn't update dashboard visibility for [${space.id}]: ${e}`,
      );
      failure = "Couldn't save this setting. Try again.";
    } finally {
      visibilityBusy = false;
    }
  }

  let safetyCopies = $state(0);

  async function togglePassword() {
    passwordOpen = !passwordOpen;
    if (!passwordOpen) return;
    void listSyncSnapshots()
      .then(copies => (safetyCopies = copies.length))
      .catch(() => (safetyCopies = 0));
    await tick();
    passwordField?.focus({ preventScroll: false });
  }

  async function deleteSafetyCopies() {
    try {
      await deleteSyncSnapshots();
      safetyCopies = 0;
    } catch (e) {
      passwordFailure = `Couldn't delete the safety copies: ${e instanceof Error ? e.message : String(e)}`;
    }
  }

  async function protect() {
    if (!store.allows("protectSpace")) return;
    if (!password) {
      passwordFailure = "Enter a password";
      return;
    }
    if (password !== confirm) {
      passwordFailure = "Those passwords don't match";
      return;
    }
    protecting = true;
    passwordFailure = "";
    conflicts = [];
    try {
      await lockSpace(space.id, password);
      forgetMemoryList();
      password = "";
      confirm = "";
      onclose();
      await invalidate("spaces:list");
      await goto("/", { invalidateAll: true });
    } catch (e) {
      if (e && typeof e === "object" && "message" in e) {
        passwordFailure = String(e.message);
        if ("conflicts" in e && Array.isArray(e.conflicts))
          conflicts = e.conflicts;
      } else passwordFailure = e instanceof Error ? e.message : String(e);
      if (!conflicts.length)
        logPanelError(`Protect space stage=seal: ${passwordFailure}`);
    } finally {
      protecting = false;
    }
  }

  async function unprotect() {
    if (!store.sealed || !store.allows("removeProtection")) return;
    if (!password) {
      passwordFailure = "Enter this space's password";
      return;
    }
    protecting = true;
    passwordFailure = "";
    try {
      const slug = await store.removeProtection(password);
      password = "";
      onclose();
      await goto(`/spaces/${slug}`, { invalidateAll: true });
    } catch (e) {
      passwordFailure = e instanceof Error ? e.message : String(e);
    } finally {
      protecting = false;
    }
  }

  async function toggleTag(tag: string) {
    if (!store.allows("hiddenTags")) return;
    const key = tagKey(tag);
    if (hidden.has(key)) hidden.delete(key);
    else hidden.set(key, tag);
    try {
      await setLockedTags(space.id, [...hidden.values()]);
      flash("password");
    } catch (e) {
      logPanelError(`Couldn't save hidden tags for [${space.id}]: ${e}`);
      passwordFailure = "Couldn't save the hidden tags. Try again.";
    }
  }

  async function removeSpace() {
    if (store.sealed) return;
    if (!store.allows("deleteSpace")) return;
    deleting = true;
    try {
      await deleteSpace(space.id);
      onclose();
      await goto("/");
    } finally {
      deleting = false;
    }
  }

  async function showProtectedDelete() {
    if (!store.sealed || !store.allows("deleteSpace")) return;
    deleteFailure = "";
    try {
      deletion = await store.deletePreview();
    } catch (e) {
      deleteFailure = e instanceof Error ? e.message : String(e);
    }
  }

  async function deleteProtected() {
    if (!store.sealed || !store.allows("deleteSpace") || !deletion) return;
    if (!deletePassword) {
      deleteFailure = "Enter this space's password";
      return;
    }
    deleting = true;
    deleteFailure = "";
    try {
      await store.deleteProtected(deletePassword, deletion.confirmation);
      deletePassword = "";
      onclose();
      await goto("/", { invalidateAll: true });
    } catch (e) {
      deleteFailure = e instanceof Error ? e.message : String(e);
    } finally {
      deleting = false;
    }
  }

  const deletionSummary = $derived(
    deletion ? protectedDeleteSummary(getSpaceLabel(space), deletion) : "",
  );

  async function closeIconPicker() {
    iconOpen = false;
    await tick();
    iconButton?.focus({ preventScroll: true });
  }
</script>

{#snippet savedTag(key: string)}
  <span class="saved" class:on={savedKey === key} aria-live="polite"
    >{savedKey === key ? "Saved" : ""}</span
  >
{/snippet}

<input
  bind:this={coverInput}
  type="file"
  accept="image/*"
  data-protected-space-id={store.sealed ? space.id : undefined}
  data-protected-purpose={store.sealed ? "cover" : undefined}
  class="hidden"
  onchange={onCoverFile}
/>

<aside
  id="space-panel"
  class="panel"
  class:open
  aria-label="Space panel"
  inert={!open}
>
  <div class="grab" aria-hidden="true"><i></i></div>
  <header class="head">
    <h2>Space</h2>
    <button bind:this={done} type="button" class="done" onclick={onclose}
      >Done</button
    >
  </header>

  <div class="body" bind:this={body} onfocusin={revealOpened}>
    <section class="group" data-section="scene">
      <h3>Scene {@render savedTag("scene")}</h3>
      <SceneTiles value={scene} onchange={pickScene} />
    </section>

    <section class="group" data-section="name">
      <h3>
        <label for="space-name">Name and icon</label>
        {@render savedTag("name")}
      </h3>
      <div class="name-row">
        <button
          bind:this={iconButton}
          type="button"
          class="icon-button"
          aria-label="Icon"
          aria-expanded={iconOpen}
          onclick={() => (iconOpen = !iconOpen)}>{spaceGlyph(space)}</button
        >
        <input
          id="space-name"
          bind:value={nameDraft}
          onfocus={() => (nameFocused = true)}
          onblur={() => {
            nameFocused = false;
            void saveName();
          }}
          oninput={queueName}
          onkeydown={event => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            void saveName();
          }}
          placeholder="Name this space"
          class="field"
        />
      </div>
      <div bind:this={iconBlock}>
        <SpaceIconPicker
          open={iconOpen}
          {icon}
          onpick={pickIcon}
          onclose={closeIconPicker}
        />
      </div>
      <div class="cover">
        <span class="cover-label">Cover {@render savedTag("cover")}</span>
        <div class="cover-row">
          {#each covers as attachmentId (attachmentId)}
            {#await store.coverImage(attachmentId) then url}
              {#if url}
                {@const current = space.image_attachment_id === attachmentId}
                <button
                  type="button"
                  class="cover-choice"
                  class:current
                  aria-pressed={current}
                  aria-label="Use as cover"
                  onclick={() => chooseCover(attachmentId)}
                >
                  <img src={url} alt="" />
                </button>
              {/if}
            {/await}
          {/each}
          <button
            type="button"
            class="link"
            disabled={busy}
            onclick={() => coverInput?.click()}
            >{space.image_attachment_id ? "Replace" : "Add image"}</button
          >
          {#if space.image_attachment_id}
            <button
              type="button"
              class="link quiet"
              disabled={busy}
              onclick={removeCover}>Remove</button
            >
          {/if}
        </div>
      </div>
    </section>

    {#if query}
      <section class="group" data-section="search">
        <h3>Search</h3>
        <QueryTokens
          scope={space}
          value={query.blocks}
          readonly
          pinned={query.pinned_dates}
        />
        <a
          class="link"
          href={queryHref}
          data-sveltekit-preload-data={store.sealed ? "off" : undefined}
          onclick={onclose}>Edit search</a
        >
      </section>
    {/if}

    {#if store.allows("dashboardVisibility")}<section
        class="group row"
        data-section="dashboard"
      >
        <div>
          <h3 id="space-dashboard-label">
            Hide from dashboard {@render savedTag("dashboard")}
          </h3>
          <p id="space-dashboard-description">
            Memories stay in this space and in search.
          </p>
        </div>
        <Switch
          checked={!!space.hide_from_dashboard}
          disabled={visibilityBusy}
          busy={visibilityBusy}
          labelledby="space-dashboard-label"
          describedby="space-dashboard-description"
          onchange={toggleDashboardVisibility}
        />
      </section>{/if}

    {#if failure}<p class="failure" role="alert">{failure}</p>{/if}

    {#if store.allows("protectSpace")}<section
        class="group"
        data-section="password"
      >
        <button
          type="button"
          class="disclosure"
          aria-expanded={passwordOpen}
          aria-controls="space-password"
          onclick={togglePassword}
        >
          <span>
            <span class="disclosure-title"
              >Password {@render savedTag("password")}</span
            >
            <span class="hint">
              {space.is_automatic
                ? "Off. Ask for a password each time you open this space; new matches join when it is open."
                : "Off. Ask for a password each time you open this space."}
            </span>
          </span>
          <svg viewBox="0 0 24 24" class:flip={passwordOpen} aria-hidden="true"
            ><path d="M7 10l5 5 5-5" /></svg
          >
        </button>
        {#if passwordOpen}
          <form
            bind:this={passwordForm}
            id="space-password"
            class="password"
            onsubmit={event => {
              event.preventDefault();
              void protect();
            }}
          >
            <input
              bind:this={passwordField}
              bind:value={password}
              type="password"
              autocomplete="new-password"
              placeholder="New password"
              aria-label="New password"
              class="field"
            />
            <input
              bind:value={confirm}
              type="password"
              autocomplete="new-password"
              placeholder="Confirm password"
              aria-label="Confirm password"
              class="field"
            />
            {#if allTags.length > 0}
              <p class="small" id="space-hidden-tags">
                Hide these tags from search while it is locked
              </p>
              <div
                class="chips"
                aria-labelledby="space-hidden-tags"
                role="group"
              >
                {#each allTags as tag (tag)}
                  <button
                    type="button"
                    aria-pressed={hidden.has(tagKey(tag))}
                    onclick={() => toggleTag(tag)}>#{tag}</button
                  >
                {/each}
              </div>
            {/if}
            {#if passwordFailure}
              <p class="failure" role="alert">{passwordFailure}</p>
              {#each conflicts as conflict (conflict.memory_id)}
                <a
                  class="link"
                  href={`/sync/conflicts?memory=${encodeURIComponent(conflict.memory_id)}`}
                  >Resolve {conflict.title}</a
                >
              {/each}
            {/if}
            {#if safetyCopies > 0}
              <p class="small" data-testid="protect-safety-copies">
                Safety copies made before syncing with a new device still hold
                these memories without protection until they expire.
                <button type="button" class="link" onclick={deleteSafetyCopies}
                  >Delete them</button
                >
              </p>
            {/if}
            <button type="submit" class="primary" disabled={protecting}
              >{protecting ? "Protecting…" : "Protect space"}</button
            >
          </form>
        {/if}
      </section>{/if}

    {#if store.sealed && store.allows("removeProtection")}<section
        class="group"
        data-section="password"
      >
        <button
          type="button"
          class="disclosure"
          aria-expanded={passwordOpen}
          aria-controls="space-password"
          onclick={togglePassword}
        >
          <span>
            <span class="disclosure-title">Password</span>
            <span class="hint"
              >On. Asks for the password each time you open this space.</span
            >
          </span>
          <svg viewBox="0 0 24 24" class:flip={passwordOpen} aria-hidden="true"
            ><path d="M7 10l5 5 5-5" /></svg
          >
        </button>
        {#if passwordOpen}
          <form
            bind:this={passwordForm}
            id="space-password"
            class="password"
            onsubmit={event => {
              event.preventDefault();
              void unprotect();
            }}
          >
            <p class="small">
              Removing protection makes everything in this space readable
              without the password, on every device.
            </p>
            <input
              bind:this={passwordField}
              bind:value={password}
              type="password"
              autocomplete="current-password"
              placeholder="Password"
              aria-label="Password"
              class="field"
            />
            {#if passwordFailure}
              <p class="failure" role="alert">{passwordFailure}</p>
            {/if}
            <button type="submit" class="danger" disabled={protecting}
              >{protecting ? "Removing…" : "Remove protection"}</button
            >
          </form>
        {/if}
      </section>{/if}

    {#if store.sealed && store.allows("deleteSpace")}<section
        class="group end"
        data-section="delete"
      >
        {#if deletion}
          <form
            class="password"
            onsubmit={event => {
              event.preventDefault();
              void deleteProtected();
            }}
          >
            <p>{deletionSummary}</p>
            <input
              bind:value={deletePassword}
              type="password"
              autocomplete="current-password"
              placeholder="Password"
              aria-label="Password to delete"
              class="field"
            />
            {#if deleteFailure}
              <p class="failure" role="alert">{deleteFailure}</p>
            {/if}
            <div class="confirm">
              <button
                type="button"
                class="quiet"
                onclick={() => {
                  deletion = null;
                  deletePassword = "";
                  deleteFailure = "";
                }}>Cancel</button
              >
              <button type="submit" class="danger" disabled={deleting}
                >{deleting ? "Deleting…" : "Delete space"}</button
              >
            </div>
          </form>
        {:else}
          {#if deleteFailure}
            <p class="failure" role="alert">{deleteFailure}</p>
          {/if}
          <button type="button" class="danger" onclick={showProtectedDelete}
            >Delete space</button
          >
        {/if}
      </section>{:else if store.allows("deleteSpace")}<section
        class="group end"
        data-section="delete"
      >
        {#if confirmDelete}
          <p>Deleting a space is permanent. The memories in it stay.</p>
          <div class="confirm">
            <button
              type="button"
              class="quiet"
              onclick={() => (confirmDelete = false)}>Cancel</button
            >
            <button
              type="button"
              class="danger"
              disabled={deleting}
              onclick={removeSpace}
              >{deleting ? "Deleting…" : "Delete space"}</button
            >
          </div>
        {:else}
          <button
            type="button"
            class="danger"
            onclick={() => (confirmDelete = true)}>Delete space</button
          >
        {/if}
      </section>{/if}
  </div>
</aside>

<style>
  .panel {
    position: fixed;
    z-index: 61;
    right: 0;
    bottom: var(--app-keyboard-inset-height, 0px);
    left: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    max-height: min(
      58dvh,
      620px,
      calc(
        var(--app-visible-height, 100dvh) - var(--app-safe-area-top, 0px) - 8px
      )
    );
    overflow: hidden;
    border-top: 1px solid var(--nk-hairline);
    border-radius: 16px 16px 0 0;
    background: rgb(6 8 12);
    color: rgb(255 255 255 / 0.74);
    font-family: var(--font-sans);
    font-size: 0.8125rem;
    visibility: hidden;
    transform: translate3d(0, 24px, 0);
    opacity: 0;
    transition:
      transform 240ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 160ms ease,
      visibility 0s linear 240ms;
  }

  .panel.open {
    visibility: visible;
    transform: none;
    opacity: 1;
    transition:
      transform 240ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 160ms ease;
  }

  .grab {
    display: grid;
    flex: none;
    place-items: center;
    height: 22px;
  }

  .grab i {
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: rgb(255 255 255 / 0.3);
  }

  .head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    padding: 0 14px 0 18px;
  }

  .head h2 {
    margin: 0;
    font-family: var(--font-sans);
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.02em;
    color: rgb(255 255 255 / 0.5);
  }

  .done {
    min-height: 44px;
    padding: 0 8px;
    border-radius: 8px;
    color: var(--nk-cyan);
    font-size: 0.875rem;
    font-weight: 500;
    cursor: pointer;
  }

  .body {
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0 18px calc(24px + var(--app-safe-area-bottom, 0px));
  }

  .group {
    padding: 14px 0;
    border-top: 1px solid rgb(255 255 255 / 0.07);
  }

  .group:first-child {
    border-top: 0;
  }

  .group h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 8px;
    font-family: var(--font-sans);
    font-size: 0.9rem;
    font-weight: 500;
    color: rgb(255 255 255 / 0.92);
  }

  .group p {
    margin: 0;
    font-size: 0.75rem;
    line-height: 1.4;
    color: rgb(255 255 255 / 0.55);
  }

  .group.row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .group.row h3 {
    margin-bottom: 2px;
  }

  .saved {
    font-size: 0.6875rem;
    font-weight: 400;
    color: var(--nk-cyan);
    opacity: 0;
    transition: opacity 400ms ease;
  }

  .saved.on {
    opacity: 0.85;
  }

  .name-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .icon-button {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: rgb(255 255 255 / 0.08);
    font-size: 1.4rem;
    line-height: 1;
    color: rgb(255 255 255 / 0.9);
    cursor: pointer;
  }

  .field {
    box-sizing: border-box;
    width: 100%;
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: var(--nk-radius-inner, 7px);
    background: rgb(255 255 255 / 0.05);
    color: rgb(255 255 255 / 0.92);
    font-size: 0.95rem;
    outline: none;
  }

  .field::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  .field:focus {
    border-color: var(--nk-cyan);
  }

  .cover {
    margin-top: 12px;
  }

  .cover-label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.75rem;
    color: rgb(255 255 255 / 0.55);
  }

  .cover-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }

  .cover-choice {
    width: 44px;
    height: 44px;
    overflow: hidden;
    border-radius: 8px;
    opacity: 0.6;
    cursor: pointer;
  }

  .cover-choice.current {
    opacity: 1;
    box-shadow: inset 0 0 0 2px var(--nk-cyan);
  }

  .cover-choice img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 0 4px;
    color: var(--nk-cyan);
    font-size: 0.8125rem;
    font-weight: 500;
    text-decoration: none;
    cursor: pointer;
  }

  .link.quiet,
  .quiet {
    color: rgb(255 255 255 / 0.7);
  }

  .disclosure {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    text-align: left;
    cursor: pointer;
  }

  .disclosure-title {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 2px;
    font-size: 0.9rem;
    font-weight: 500;
    color: rgb(255 255 255 / 0.92);
  }

  .hint {
    display: block;
    font-size: 0.75rem;
    line-height: 1.4;
    color: rgb(255 255 255 / 0.55);
  }

  .disclosure svg {
    flex: none;
    width: 20px;
    height: 20px;
    fill: none;
    stroke: rgb(255 255 255 / 0.5);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 180ms ease;
  }

  .disclosure svg.flip {
    transform: rotate(180deg);
  }

  .password {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 12px;
  }

  .small {
    margin-top: 4px !important;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chips button {
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid rgb(255 255 255 / 0.12);
    border-radius: 999px;
    font-size: 0.78rem;
    color: rgb(255 255 255 / 0.7);
    cursor: pointer;
  }

  .chips button[aria-pressed="true"] {
    border-color: rgb(127 208 240 / 0.4);
    background: rgb(127 208 240 / 0.18);
    color: var(--nk-cyan-soft);
  }

  .primary {
    min-height: 44px;
    margin-top: 4px;
    border-radius: var(--nk-radius-inner, 7px);
    background: var(--nk-cyan);
    color: rgb(9 9 11);
    font-size: 0.8125rem;
    font-weight: 500;
    cursor: pointer;
  }

  .primary:disabled,
  .danger:disabled,
  .link:disabled {
    cursor: not-allowed;
    opacity: 0.6;
  }

  .failure {
    color: #fb7185 !important;
  }

  .confirm {
    display: flex;
    gap: 12px;
    margin-top: 4px;
  }

  .confirm button,
  .end > button {
    min-height: 44px;
    font-size: 0.8125rem;
    font-weight: 500;
    cursor: pointer;
  }

  .danger {
    color: #fb7185;
  }

  .panel :global(.tokens) {
    margin: 0 0 2px;
    justify-content: flex-start;
  }

  button:focus-visible,
  a:focus-visible,
  .field:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  @media (min-width: 900px) {
    .panel {
      z-index: 45;
      top: max(var(--app-safe-area-top, 0px), 48px);
      bottom: var(--app-safe-area-bottom, 0px);
      left: auto;
      width: var(--detail-panel-width, 400px);
      max-height: none;
      border-top: 0;
      border-left: 1px solid var(--nk-hairline);
      border-radius: 0;
      transform: translate3d(24px, 0, 0);
    }

    .grab {
      display: none;
    }

    .head {
      padding-top: 10px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .panel,
    .saved,
    .disclosure svg {
      transition: none;
    }
  }
</style>
