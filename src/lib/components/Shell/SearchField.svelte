<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import type { Space } from "$lib/db";
  import { createLockedSpaceAuth } from "$lib/utils/lockedSpaceAuth.svelte";
  import { palette } from "../Palette/paletteState.svelte";
  import { searchShortcutHint } from "../Palette/shortcut";
  import { getSpaceLabel } from "$lib/utils/spaces";
  import SpaceGlyph from "$lib/components/Spaces/SpaceGlyph.svelte";
  import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { formatDate } from "$lib/utils/formatDate";
  import {
    blockText,
    blocksKey,
    hasSeparator,
    passwordDraftFrom,
  } from "$lib/search/blocks";
  import { isPhonePlatform } from "$lib/utils";
  import { outsideReaction } from "$lib/utils/focusEvents";
  import {
    interceptPasswordInsertion,
    readPasswordInput,
    syncPasswordInput,
    type PasswordInputEdit,
  } from "$lib/utils/passwordInput";
  import Glyph from "./Glyph.svelte";
  import QuietLine from "./QuietLine.svelte";
  import SearchBlock from "./SearchBlock.svelte";
  import SearchDateMenu from "./SearchDateMenu.svelte";
  import SearchDropdown from "./SearchDropdown.svelte";
  import SearchSuggestions from "./SearchSuggestions.svelte";
  import { dateBlockLabel } from "./dateLabel";
  import {
    optionId,
    toggleExcludeText,
    type DropdownRow,
  } from "./dropdownModel";
  import { search as mainSearch, type SearchModel } from "./search.svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { saveSearchAndLand } from "$lib/spaces/saveSearch";
  import { notice } from "$lib/runes/activity.svelte";
  import { errorDetails } from "$lib/utils/errorDetails";
  import {
    blockStatusAt,
    choiceBlockText,
    dateChunk,
    menuRows,
    openedMenu,
    poolPrefixFor,
    stepMenuCursor,
    typedMenu,
  } from "./searchMenu";
  import {
    blockDomId,
    entryScrollTarget,
    firstSelectable,
    isImeKey,
    selectionAnnouncement,
    stepKey,
    valueToRestore,
    visibleBlocks,
    type KeyAction,
  } from "./searchKeyboard";
  import { foldDockSearch, shellUi } from "./panelState.svelte";
  import type { ShellContext } from "./types";

  const ANDROID_BACKSPACE_GAP_MS = 300;

  let {
    model = mainSearch,
    surface,
    context,
    scope,
    grid,
  }: {
    model?: SearchModel;
    surface: "row" | "dock";
    context: ShellContext;
    scope: Space | null;
    grid: MemoryGrid;
  } = $props();

  const search = $derived(model);
  let savingSpace = $state(false);
  let root = $state<HTMLElement>();
  let entry = $state<HTMLElement>();
  let menuHeight = $state(0);
  let lastAndroidBackspace = -Infinity;

  const platform = getOsType();
  const phonePlatform = isPhonePlatform(platform);
  const shortcut = searchShortcutHint(platform);

  const passwordMode = $derived(search.passwordMode);
  const modeText = $derived(passwordMode || search.commands);
  const listing = $derived(
    visibleBlocks(
      search.querySelected || passwordMode ? [] : search.committed,
      surface,
    ),
  );
  const expanded = $derived(
    surface === "dock" ? shellUi.searchOpen : search.expanded,
  );
  const inSpace = $derived(context.kind === "space");
  const showScope = $derived(!!scope && (surface === "dock" || expanded));
  const scopeSlug = $derived(scope?.slug ?? null);
  const placeholder = $derived(
    passwordMode
      ? "Space password…"
      : search.panel
        ? surface === "dock"
          ? "Search everything…"
          : "Search everything, or type > for commands"
        : search.committed.length > 0
          ? "Add to search…"
          : scope && surface === "row"
            ? `Search ${getSpaceLabel(scope)}…`
            : "Search memories…",
  );
  const selectedBlock = $derived(
    search.selected === null ? undefined : search.committed[search.selected],
  );
  const menuAllowed = $derived(
    search.focused && !modeText && !search.panel && !grid.selection.active,
  );
  const openedBlock = $derived(
    search.opened === null ? undefined : search.committed[search.opened],
  );
  const menuKey = $derived(
    search.opened !== null ? `open:${search.opened}` : `chunk:${search.chunk}`,
  );
  const blockStatuses = $derived(
    !search.local &&
      blocksKey(page.data.searchBlocks ?? []) === blocksKey(search.committed)
      ? (page.data.blockMatches ?? [])
      : [],
  );
  const menu = $derived.by(() => {
    if (!menuAllowed || search.dismissed === menuKey) return null;
    if (search.opened !== null) {
      if (!openedBlock) return null;
      const status = blockStatusAt(search.opened, blockStatuses);
      return openedMenu(openedBlock, search.pool, search.openedTyped, status);
    }
    if (search.selected !== null) return null;
    return typedMenu(search.chunk, search.pool);
  });
  const menuListRows = $derived(menuRows(menu));
  const poolPrefix = $derived.by(() => {
    if (!menuAllowed) return null;
    if (search.opened !== null) return openedBlock?.kind === "tag" ? "" : null;
    return poolPrefixFor(search.chunk);
  });
  const listed = $derived(
    !passwordMode &&
      (search.panel ||
        (!search.local && palette.goTo.length > 0) ||
        menu !== null),
  );
  const menuShift = $derived(menu === null ? 0 : menuHeight + 8);
  const activeItem = $derived(
    menu?.type === "list" &&
      search.menuCursor >= 0 &&
      search.menuCursor < menuListRows.length
      ? optionId(search.menuCursor)
      : search.selected !== null
        ? blockDomId(surface, search.selected)
        : !search.local && search.cursor >= 0 && palette.nav.length > 0
          ? `palette-item-${search.cursor}`
          : undefined,
  );
  const staysOnPage = $derived(inSpace && search.panel);

  const auth = createLockedSpaceAuth({
    onSuccess(space) {
      search.text = "";
      search.closePower();
      void goto(`/vault/${space.space_id}`);
    },
    clearDraft: draft => search.dismissPassword(draft),
  });

  $effect(() => {
    if (surface === "dock" && !shellUi.searchOpen && !search.carrying)
      auth.dismissFeedback();
  });

  $effect(() => {
    if (search.local) return;
    const blocks = page.data.searchBlocks ?? [];
    const key = blocksKey(blocks);
    untrack(() => {
      if (search.absorbEcho(key)) return;
      if (passwordMode || search.commands) return;
      if (key === search.fieldKey) return;
      search.showBlocks(blocks);
    });
  });

  $effect(() => {
    void menuKey;
    untrack(() => (search.menuCursor = -1));
  });

  $effect(() => {
    const shown = menu !== null;
    untrack(() => (search.menuShown = shown));
    return () => {
      search.menuShown = false;
    };
  });

  $effect(() => {
    const prefix = poolPrefix;
    if (prefix === null) return;
    untrack(() => void search.loadPool(prefix));
  });

  $effect(() => {
    void blocksKey(search.committed);
    untrack(() => void search.readCommitted());
  });

  function onInput(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const inputEvent = event instanceof InputEvent ? event : null;
    applyInput(
      input,
      readPasswordInput(input, search.passwordDraft, inputEvent?.data),
      inputEvent?.isComposing ?? false,
    );
  }

  function applyInput(
    input: HTMLInputElement,
    edit: PasswordInputEdit,
    composing: boolean,
  ) {
    auth.clearFeedback();
    const previousDraft = search.passwordDraft;
    search.writeInput(edit.text);
    syncPasswordInput(
      input,
      edit,
      previousDraft,
      search.passwordDraft,
      search.inputText,
    );
    afterTyping(composing);
  }

  function onPasswordInsertion(event: InputEvent | ClipboardEvent): boolean {
    if (!search.acceptsPasswords) return false;
    const edit = interceptPasswordInsertion(
      event,
      search.passwordDraft,
      text => !!passwordDraftFrom(text),
    );
    if (!edit) return false;
    applyInput(
      event.currentTarget as HTMLInputElement,
      edit,
      event instanceof InputEvent && event.isComposing,
    );
    return true;
  }

  function afterTyping(composing: boolean) {
    search.cancelPush();
    if (!search.local) palette.reset();
    const value = search.text;
    if (passwordMode || search.commands) return;
    if (inSpace && search.power) return;
    if (!composing && hasSeparator(search.chunk)) {
      void search.splitTyped(scopeSlug);
      syncInputToChunk();
      return;
    }
    search.schedulePush(value, scopeSlug);
  }

  function syncInputToChunk() {
    const input = search.input;
    if (!input) return;
    const restored = valueToRestore(input.value, search.inputText);
    if (restored !== null) input.value = restored;
  }

  async function leaveScope() {
    const href = inSpace ? "/" : await search.hrefFor();
    if (href) void goto(href, { reset: false });
  }

  function pickRecent(query: string) {
    if (passwordMode) return;
    void search.load(query, scopeSlug);
    search.focus();
  }

  function clear() {
    auth.clearFeedback();
    if (passwordMode) {
      search.dismissPassword();
      search.focus();
      return;
    }
    search.text = "";
    if (!staysOnPage) void search.commit("", scopeSlug);
    search.closePower();
    search.focus();
  }

  function fold() {
    auth.dismissFeedback();
    search.blur();
    foldDockSearch(search);
  }

  function enterResults() {
    grid.focusResults();
  }

  function keepFocus(event: Event) {
    event.preventDefault();
  }

  function setChunk(text: string) {
    search.writeInput(text);
    syncInputToChunk();
    search.focus();
  }

  async function promoteChunk(text: string) {
    setChunk(text);
    await search.promote(scopeSlug);
    search.focus();
  }

  async function replaceOpened(text: string, keepOpen = false) {
    if (search.opened === null) return;
    await search.replaceBlock(search.opened, text, scopeSlug, keepOpen);
    search.focus();
  }

  async function toggleExclude() {
    if (openedBlock && search.opened !== null) {
      const flipped = { ...openedBlock, negated: !openedBlock.negated };
      await replaceOpened(blockText(flipped), true);
      return;
    }
    setChunk(toggleExcludeText(search.chunk));
  }

  async function runRow(row: DropdownRow) {
    if (passwordMode) return;
    const { action } = row;
    if (action.type === "start") setChunk(action.text);
    else if (action.type === "toggleExclude") await toggleExclude();
    else if (search.opened !== null)
      await replaceOpened(choiceBlockText(action));
    else await promoteChunk(choiceBlockText(action));
  }

  function refineDate(text: string) {
    if (passwordMode) return;
    if (search.opened !== null) {
      search.openedTyped = text;
      return;
    }
    const negated = menu?.type === "date" && menu.negated;
    search.chunk = dateChunk(negated, text);
    syncInputToChunk();
    search.schedulePush(search.text, scopeSlug);
  }

  async function commitDate(text: string) {
    if (passwordMode) return;
    const negated = menu?.type === "date" && menu.negated;
    const written = dateChunk(negated, text);
    if (search.opened !== null) await replaceOpened(written);
    else await promoteChunk(written);
  }

  function dismissMenu() {
    if (search.opened !== null) search.deselect();
    else search.dismissed = menuKey;
  }

  function openBlockAt(index: number) {
    if (passwordMode) return;
    if (search.committed[index]?.kind === "text") {
      search.pullBackToChunk(index);
      syncInputToChunk();
    } else {
      search.openBlock(index);
    }
    search.focus();
  }

  function followMenuKey(event: KeyboardEvent): boolean {
    if (event.ctrlKey || event.metaKey || event.altKey || !menu) return false;
    if (event.key === "Escape" && search.opened === null) {
      event.preventDefault();
      dismissMenu();
      return true;
    }
    if (menu.type !== "list") return false;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      search.menuCursor = stepMenuCursor(
        search.menuCursor,
        step,
        menuListRows.length,
      );
      return true;
    }
    const row = menuListRows[search.menuCursor];
    if (event.key !== "Enter" || !row) return false;
    event.preventDefault();
    void runRow(row);
    return true;
  }

  async function runKeyAction(action: KeyAction) {
    switch (action.type) {
      case "remove":
        await search.removeBlock(action.index, scopeSlug);
        return;
      case "open":
        openBlockAt(action.index);
        return;
      case "leaveScope":
        void leaveScope();
        return;
      case "promote":
        if ((!search.local && palette.takeFromField()) || staysOnPage) return;
        if (!(await search.promote(scopeSlug))) return;
        if (action.hideKeyboard) search.blur();
        return;
      case "enterResults":
      case "hideKeyboard":
        if (search.panel) {
          palette.takeFromField();
          return;
        }
        if (action.type === "hideKeyboard") search.blur();
        else enterResults();
        return;
    }
  }

  async function followKeyboardModel(
    event: KeyboardEvent | InputEvent,
    key: string,
    shift = false,
    modified = false,
  ): Promise<boolean> {
    if (key === "Backspace" && event instanceof KeyboardEvent && event.repeat)
      return false;
    const input = event.currentTarget as HTMLInputElement;
    const count = search.querySelected ? 0 : search.committed.length;
    const { action, selected } = stepKey({
      key,
      shift,
      modified,
      chunk: search.inputText,
      caretAtStart: input.selectionStart === 0 && input.selectionEnd === 0,
      blockCount: count,
      selected: search.selected,
      firstSelectable: firstSelectable(count, surface),
      hasScope: !!scope && !search.sealed,
      phone: phonePlatform,
    });
    if (selected !== search.selected) search.selectBlock(selected);
    if (action.type === "pass") return false;
    event.preventDefault();
    if (action.type !== "hold") await runKeyAction(action);
    return true;
  }

  function androidBackspaceContinues(event: Event): boolean {
    const gap = event.timeStamp - lastAndroidBackspace;
    lastAndroidBackspace = event.timeStamp;
    return gap < ANDROID_BACKSPACE_GAP_MS;
  }

  function onBeforeInput(event: InputEvent) {
    if (onPasswordInsertion(event)) return;
    if (
      platform !== "android" ||
      modeText ||
      event.defaultPrevented ||
      event.isComposing ||
      event.inputType !== "deleteContentBackward"
    )
      return;
    if (androidBackspaceContinues(event)) return;
    if (
      search.committed.length === 0 ||
      (search.selected === null && search.inputText !== "")
    )
      return;
    void followKeyboardModel(event, "Backspace");
  }

  async function submitModeText(event: KeyboardEvent) {
    event.preventDefault();
    if (passwordMode) {
      await auth.trySubmit(search.passwordDraft);
      return;
    }
    palette.takeFromField();
  }

  async function onKeydown(event: KeyboardEvent) {
    auth.clearFeedback();
    if (isImeKey(event)) return;
    if (!modeText && followMenuKey(event)) return;
    if (
      !modeText &&
      platform === "android" &&
      event.key === "Backspace" &&
      androidBackspaceContinues(event)
    )
      return;
    if (
      !modeText &&
      (await followKeyboardModel(
        event,
        event.key,
        event.shiftKey,
        event.ctrlKey || event.metaKey || event.altKey,
      ))
    )
      return;
    if (
      search.local &&
      !passwordMode &&
      ((event.key === "Enter" && (event.metaKey || event.ctrlKey)) ||
        event.key === "Escape")
    )
      return;
    if (event.key === "Escape") {
      event.preventDefault();
      if (passwordMode) clear();
      else if (search.panel) palette.closePalette();
      else if (search.editableText) clear();
      else search.blur();
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (search.commands && !search.panel) search.openPower();
      if (search.local || palette.nav.length === 0) return;
      event.preventDefault();
      palette.move(event.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (event.key === "Enter" && modeText) await submitModeText(event);
  }

  function onFocus() {
    search.focused = true;
    search.dismissed = null;
    shellUi.searchFocused = true;
    if (surface === "dock") shellUi.searchOpen = true;
  }

  function onBlur() {
    if (search.carrying) return;
    search.focused = false;
    search.deselect();
    shellUi.searchFocused = false;
    if (!passwordMode && search.panel) palette.closePalette();
    if (surface === "dock" && !search.expanded) foldDockSearch();
  }

  onDestroy(() => search.cancelPush());

  function focusInput(event: MouseEvent) {
    if ((event.target as HTMLElement).closest("button")) return;
    search.focus();
  }

  $effect(() => {
    void search.committed;
    void search.chunk;
    if (!entry) return;
    const pill =
      search.querySelected || search.selected === null
        ? null
        : entry.querySelector<HTMLElement>('[data-selected="true"]');
    entry.scrollLeft = entryScrollTarget({
      pill: pill && { left: pill.offsetLeft, width: pill.offsetWidth },
      scrollLeft: entry.scrollLeft,
      clientWidth: entry.clientWidth,
      scrollWidth: entry.scrollWidth,
    });
  });

  function bindInput(node: HTMLInputElement) {
    search.input = node;
    search.focused = document.activeElement === node;
    shellUi.searchFocused = search.focused;
    search.claimHandoff(node);
    return () => {
      if (search.input === node) search.input = null;
    };
  }

  async function saveAsSpace() {
    if (search.local || passwordMode || savingSpace) return;
    savingSpace = true;
    try {
      await saveSearchAndLand({
        blocks: search.blocks,
        color: page.url.searchParams.get("color"),
      });
    } catch (error) {
      void logError(
        `Couldn't save the search as a space: ${errorDetails(error)}`,
      );
      notice.error("Couldn't save as a space", errorDetails(error), {
        label: "Retry",
        run: saveAsSpace,
      });
    } finally {
      savingSpace = false;
    }
  }
</script>

<div
  bind:this={root}
  role="presentation"
  onclick={focusInput}
  class="field in-{surface}"
  data-expanded={expanded}
  data-password={passwordMode}
  data-error={passwordMode && auth.error}
  data-invalid={search.invalid !== null}
>
  <div class="inner">
    <Glyph
      name={passwordMode ? "lock" : "search"}
      size={surface === "row" ? 17 : 19}
      class={passwordMode || search.focused
        ? "text-(--nk-cyan)"
        : "text-white/55"}
    />
    {#if showScope && scope}
      {#if inSpace}
        <span class="scope">
          <SpaceGlyph space={scope} size={13} />
          {getSpaceLabel(scope)}
        </span>
      {:else}
        <button
          type="button"
          class="scope"
          aria-label="Leave {getSpaceLabel(scope)}"
          onclick={leaveScope}
        >
          <SpaceGlyph space={scope} size={13} />
          {getSpaceLabel(scope)}
          <Glyph name="close" size={12} class="text-white/60" />
        </button>
      {/if}
    {/if}
    <div bind:this={entry} class="entry">
      {#if listing.shown.length > 0}
        <ul class="blocks" aria-label="Search terms">
          {#if listing.hidden > 0}
            <li class="more" aria-label="{listing.hidden} earlier terms">
              +{listing.hidden}
            </li>
          {/if}
          {#each listing.shown as { block, index } (`${index}:${blockText(block)}`)}
            <li>
              <SearchBlock
                id={blockDomId(surface, index)}
                {block}
                label={dateBlockLabel(block, search.readings[blockText(block)])}
                selected={search.selected === index}
                opened={search.opened === index}
                onopen={() => openBlockAt(index)}
                onremove={restoreFocus => {
                  void search.removeBlock(index, scopeSlug);
                  if (restoreFocus) search.focus();
                }}
              />
            </li>
          {/each}
        </ul>
      {/if}
      <input
        {@attach bindInput}
        value={search.inputText}
        onbeforeinput={onBeforeInput}
        oninput={onInput}
        onpaste={onPasswordInsertion}
        onkeydown={onKeydown}
        oncompositionend={() => afterTyping(false)}
        onfocus={outsideReaction(onFocus)}
        onblur={outsideReaction(onBlur)}
        type={passwordMode ? "password" : "search"}
        data-search-input
        role={passwordMode ? undefined : "combobox"}
        aria-label={passwordMode ? "Space password" : "Search memories"}
        aria-expanded={passwordMode ? undefined : listed}
        aria-controls={passwordMode ? undefined : "search-popup"}
        aria-autocomplete={passwordMode ? undefined : "list"}
        aria-activedescendant={passwordMode ? undefined : activeItem}
        aria-invalid={search.invalid !== null || (passwordMode && auth.error)}
        {placeholder}
        enterkeyhint={passwordMode ? "done" : "search"}
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        readonly={auth.loading}
      />
    </div>
    {#if search.invalid}
      <span class="sr-only" role="status">{search.invalid}</span>
    {/if}
    {#if selectedBlock}
      <span class="sr-only" role="status" data-selection-status>
        {selectionAnnouncement(blockText(selectedBlock))}
      </span>
    {/if}
    {#if auth.loading}
      <span class="verifying">Verifying…</span>
    {:else if surface === "dock"}
      <button
        type="button"
        class="clear fold"
        aria-label="Close search"
        onclick={fold}
      >
        <Glyph name="close" size={18} />
      </button>
    {:else if expanded}
      <button
        type="button"
        class="clear"
        aria-label="Clear search"
        onclick={clear}
      >
        <Glyph name="close" size={16} />
      </button>
    {/if}
    {#if !search.local && !passwordMode && context.kind === "library" && !scope && page.url.pathname === "/" && search.blocks.length > 0}
      <button
        type="button"
        class="save-space"
        disabled={savingSpace}
        onclick={saveAsSpace}>Save as space</button
      >
    {/if}
    {#if surface === "row" && !search.focused && !expanded}
      <kbd class="shortcut" aria-hidden="true">{shortcut}</kbd>
    {/if}
  </div>
</div>

<div
  role="status"
  aria-live="polite"
  data-password-feedback
  data-surface={surface}
  class="password-feedback pointer-events-none absolute inset-x-0 z-[6] flex justify-center"
>
  {#if auth.message}
    <p
      class="m-0 rounded-xl bg-[#0f141c] px-3 py-2 text-center text-xs text-red-300 shadow-lg"
    >
      {auth.message}
    </p>
  {/if}
</div>

{#if !search.local && !passwordMode && !grid.selection.active}
  <div
    class="below-menu"
    data-surface={surface}
    style:--menu-shift="{menuShift}px"
  >
    <QuietLine {surface} {grid} onPick={pickRecent} />
  </div>
{/if}
{#if !passwordMode}
  <SearchSuggestions {surface} local={search.local} />
{/if}
{#if menu?.type === "list"}
  <SearchDropdown
    menu={menu.menu}
    cursor={search.menuCursor}
    {surface}
    bind:height={menuHeight}
    onrun={runRow}
  />
{:else if menu?.type === "date"}
  <div
    id="search-popup"
    class="date-panel"
    data-surface={surface}
    role="presentation"
    onmousedown={keepFocus}
  >
    <SearchDateMenu
      typed={menu.typed}
      keysFrom={root}
      {formatDate}
      onRefine={refineDate}
      onCommit={commitDate}
      onEscape={dismissMenu}
    />
  </div>
{/if}

<style>
  .password-feedback[data-surface="row"] {
    top: calc(100% + 6px);
  }

  .password-feedback[data-surface="dock"] {
    bottom: calc(100% + var(--shell-tokens-height, 0px) + 6px);
  }

  .save-space {
    flex: none;
    font-size: 0.75rem;
    padding: 8px;
    color: var(--color-primary, #8cddff);
  }

  .below-menu {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 5;
    height: 0;
  }

  .below-menu[data-surface="row"] {
    top: 100%;
    translate: 0 var(--menu-shift, 0);
  }

  .below-menu[data-surface="dock"] {
    bottom: 100%;
    translate: 0 calc(var(--menu-shift, 0) * -1);
  }

  .date-panel {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 5;
    max-height: min(70vh, 460px);
    overflow-y: auto;
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
    background: #0f141c;
    padding: 10px;
    box-shadow: 0 18px 44px -12px rgb(0 0 0 / 0.75);
  }

  .date-panel[data-surface="row"] {
    top: calc(100% + 8px);
  }

  .date-panel[data-surface="dock"] {
    bottom: calc(100% + 10px + var(--shell-tokens-height, 0px));
  }

  .field {
    position: relative;
    overflow: hidden;
    border-radius: 9999px;
    background: var(--nk-surface);
    box-shadow: inset 0 0 0 1px var(--nk-hairline);
    color: rgb(255 255 255 / 0.9);
    transform-origin: left center;
    transition: box-shadow 160ms ease;
  }

  .in-dock[data-expanded="true"] {
    box-shadow: inset 0 0 0 1px var(--nk-hairline-match);
  }

  .field:focus-within {
    box-shadow: inset 0 0 0 1.5px var(--nk-cyan);
  }

  .field[data-invalid="true"],
  .field[data-error="true"] {
    box-shadow: inset 0 0 0 1.5px rgb(239 68 68 / 0.6);
  }

  .inner {
    display: flex;
    height: 100%;
    align-items: center;
    gap: 8px;
    padding: 0 14px;
    transform-origin: left center;
  }

  .in-dock {
    position: absolute;
    inset: 0;
    border-radius: 9999px;
    background: transparent;
    box-shadow: none;
    transition: none;
  }

  .in-dock .inner {
    padding: 0 8px 0 22px;
  }

  .in-dock:focus-within {
    box-shadow: none;
  }

  .in-dock::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1.5px var(--nk-cyan);
    opacity: 0;
    pointer-events: none;
    transition: opacity 160ms ease;
  }

  .in-dock:focus-within::after {
    opacity: 1;
  }

  .in-row {
    height: 100%;
    width: 100%;
    border-radius: inherit;
    background: transparent;
    box-shadow: none;
  }

  .in-row:focus-within {
    box-shadow: none;
  }

  .field[data-invalid="true"] input {
    color: rgb(252 165 165);
  }

  .entry {
    position: relative;
    display: flex;
    min-width: 0;
    flex: 1;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }

  .entry::-webkit-scrollbar {
    display: none;
  }

  .blocks {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    flex: none;
    border-radius: 8px;
    padding: 0 6px;
    font-size: 12px;
    line-height: 24px;
    color: rgb(255 255 255 / 0.55);
  }

  input {
    min-width: 96px;
    flex: 1 0 96px;
    background: transparent;
    font-size: 16px;
    outline: none;
  }

  .in-row input {
    font-size: 13px;
  }

  .in-row input::placeholder {
    color: rgb(255 255 255 / 0.45);
  }

  .blocks :global(.block:not([data-selected="true"])) {
    background: transparent;
  }

  .blocks :global([data-kind="date"]),
  .blocks :global([data-kind="date"] .mark) {
    color: var(--nk-cyan-soft);
  }

  .blocks :global([data-kind="tag"]),
  .blocks :global([data-kind="tag"] .mark) {
    color: var(--nk-cyan);
  }

  .in-dock input {
    min-width: 72px;
    flex-basis: 72px;
  }

  input::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .scope {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    max-width: 40%;
    overflow: hidden;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.08);
    padding: 3px 8px;
    font-size: 12px;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: rgb(255 255 255 / 0.85);
  }

  button.scope:hover {
    background: rgb(255 255 255 / 0.13);
  }

  .clear {
    position: relative;
    display: grid;
    width: 28px;
    height: 28px;
    flex: none;
    place-items: center;
    margin-right: -6px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.6);
  }

  .clear::after {
    content: "";
    position: absolute;
    inset: -8px -2px -8px -14px;
  }

  .clear:hover {
    color: white;
  }

  .shortcut {
    flex: none;
    border: 1px solid rgb(255 255 255 / 0.14);
    border-radius: 5px;
    padding: 0 6px;
    font: inherit;
    font-size: 11px;
    line-height: 17px;
    color: rgb(255 255 255 / 0.5);
  }

  .verifying {
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  @media (hover: none) {
    .shortcut {
      display: none;
    }
  }
</style>
