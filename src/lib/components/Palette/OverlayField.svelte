<script lang="ts">
  import { goto } from "$app/navigation";
  import { passwordDraftFrom } from "$lib/search/blocks";
  import { createLockedSpaceAuth } from "$lib/utils/lockedSpaceAuth.svelte";
  import {
    interceptPasswordInsertion,
    passwordMask,
    readPasswordInput,
    syncPasswordInput,
    type PasswordInputEdit,
  } from "$lib/utils/passwordInput";
  import Glyph from "../Shell/Glyph.svelte";
  import { search } from "../Shell/search.svelte";
  import { palette } from "./paletteState.svelte";

  let { phone }: { phone: boolean } = $props();

  const passwordMode = $derived(search.passwordMode);
  const value = $derived(
    passwordMode ? passwordMask(search.passwordDraft) : search.editableText,
  );
  const auth = createLockedSpaceAuth({
    onSuccess(space) {
      palette.closePalette();
      void goto(`/vault/${space.space_id}`);
    },
    clearDraft(draft) {
      search.clearPassword(draft);
    },
  });

  const activeItem = $derived(
    search.cursor >= 0 && palette.nav.length > 0
      ? `palette-item-${search.cursor}`
      : undefined,
  );

  function onInput(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    applyInput(
      input,
      readPasswordInput(
        input,
        search.passwordDraft,
        (event as InputEvent).data,
      ),
    );
  }

  function onPasswordInsertion(event: InputEvent | ClipboardEvent) {
    const edit = interceptPasswordInsertion(
      event,
      search.passwordDraft,
      text => !!passwordDraftFrom(text),
    );
    if (edit) applyInput(event.currentTarget as HTMLInputElement, edit);
  }

  function applyInput(input: HTMLInputElement, edit: PasswordInputEdit) {
    auth.clearFeedback();
    const previousDraft = search.passwordDraft;
    search.text = edit.text;
    syncPasswordInput(input, edit, previousDraft, search.passwordDraft, value);
    palette.reset();
  }

  function onKeydown(event: KeyboardEvent) {
    auth.clearFeedback();
    if (event.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      palette.stepBack();
      return;
    }
    if (event.key === "Tab") {
      event.preventDefault();
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (palette.nav.length === 0) return;
      event.preventDefault();
      palette.move(event.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (passwordMode) void auth.trySubmit(search.passwordDraft);
    else palette.takeFromField();
  }

  function clear() {
    auth.clearFeedback();
    if (passwordMode) search.clearPassword();
    else search.text = "";
    palette.reset();
    search.focus();
  }

  function bindInput(node: HTMLInputElement) {
    search.input = node;
    node.focus();
    return () => {
      if (search.input === node) search.input = null;
    };
  }
</script>

<div class="field" data-phone={phone}>
  <Glyph name={passwordMode ? "lock" : "search"} size={18} class="glyph" />
  <input
    {@attach bindInput}
    {value}
    onbeforeinput={onPasswordInsertion}
    oninput={onInput}
    onpaste={onPasswordInsertion}
    onkeydown={onKeydown}
    type={passwordMode ? "password" : "search"}
    data-search-input
    role={passwordMode ? undefined : "combobox"}
    aria-label={passwordMode ? "Space password" : "Search everything"}
    aria-expanded={passwordMode ? undefined : true}
    aria-invalid={passwordMode && auth.error}
    aria-controls={passwordMode ? undefined : "search-popup"}
    aria-autocomplete={passwordMode ? undefined : "list"}
    aria-activedescendant={passwordMode ? undefined : activeItem}
    placeholder={passwordMode
      ? "Space password…"
      : "Search everything, or type > for commands"}
    enterkeyhint={passwordMode ? "done" : "go"}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    readonly={auth.loading}
  />
  {#if value}
    <button
      type="button"
      class="clear"
      aria-label="Clear search"
      onmousedown={event => event.preventDefault()}
      onclick={clear}
    >
      <Glyph name="close" size={16} />
    </button>
  {/if}
</div>

<div role="status" aria-live="polite" data-password-feedback>
  {#if auth.message}
    <p class="m-0 px-4 py-2 text-xs text-red-300">{auth.message}</p>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    border-bottom: 1px solid rgb(150 190 220 / 0.12);
    padding: 0 14px 0 16px;
    height: 52px;
    color: rgb(255 255 255 / 0.9);
  }

  .field :global(.glyph) {
    flex: none;
    color: rgb(255 255 255 / 0.6);
    transition: color 160ms ease;
  }

  .field:focus-within :global(.glyph) {
    color: var(--nk-cyan);
  }

  .field:has(input[aria-invalid="true"]) {
    box-shadow: inset 0 0 0 1.5px rgb(239 68 68 / 0.6);
  }

  input {
    min-width: 0;
    flex: 1;
    background: transparent;
    font-size: 15px;
    outline: none;
  }

  .field[data-phone="true"] input {
    font-size: 16px;
  }

  input::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .clear {
    display: grid;
    width: 28px;
    height: 28px;
    flex: none;
    place-items: center;
    margin-right: -6px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.6);
  }

  .clear:hover {
    color: white;
  }

  @media (prefers-reduced-motion: reduce) {
    .field :global(.glyph) {
      transition: none;
    }
  }
</style>
