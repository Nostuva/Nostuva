<script lang="ts">
  import type { MenuEntry, MenuViewState } from "./menus/types";
  import { NO_HIGHLIGHT } from "./menus/menuKeys";
  import { editorMenuCopy } from "./menus/copy";
  import { isMenuGlyph } from "./menus/menuGlyphs";
  import MenuGlyph from "./menus/MenuGlyph.svelte";

  interface Props {
    closeLabel: string;
    onPick: (index: number) => void;
    onClose: () => void;
  }

  let { closeLabel, onPick, onClose }: Props = $props();

  let entries = $state.raw<MenuEntry[]>([]);
  let highlightedIndex = $state(NO_HIGHLIGHT);
  let hint = $state<string | null>(null);
  let query = $state("");
  let itemRefs: HTMLButtonElement[] = $state([]);

  export function setState(next: MenuViewState) {
    entries = next.entries;
    highlightedIndex = next.highlightedIndex;
    hint = next.hint;
    query = next.query;
  }

  function keepEditorFocus(event: Event) {
    event.preventDefault();
  }

  function titleParts(title: string) {
    const needle = query.trim().toLowerCase();
    const at = needle ? title.toLowerCase().indexOf(needle) : -1;
    if (at < 0) return [{ text: title, match: false }];
    return [
      { text: title.slice(0, at), match: false },
      { text: title.slice(at, at + needle.length), match: true },
      { text: title.slice(at + needle.length), match: false },
    ].filter(part => part.text);
  }

  $effect(() => {
    itemRefs[highlightedIndex]?.scrollIntoView({ block: "nearest" });
  });
</script>

<div
  class="suggestion-menu"
  role="presentation"
  onmousedown={keepEditorFocus}
  onpointerdown={keepEditorFocus}
>
  {#if hint}
    <p class="suggestion-menu-hint">{hint}</p>
  {/if}
  {#if entries.length > 0}
    <div class="suggestion-menu-list" role="listbox">
      {#each entries as entry, index (entry.id)}
        <button
          bind:this={itemRefs[index]}
          class="suggestion-menu-item"
          class:highlighted={index === highlightedIndex}
          role="option"
          aria-selected={index === highlightedIndex}
          onclick={() => onPick(index)}
          type="button"
        >
          {#if entry.icon !== undefined}
            <span class="suggestion-menu-icon" aria-hidden="true">
              {#if isMenuGlyph(entry.icon)}
                <MenuGlyph name={entry.icon} />
              {:else}
                <span class="suggestion-menu-icon-text">{entry.icon}</span>
              {/if}
            </span>
          {/if}
          <span class="suggestion-menu-title">
            {#each titleParts(entry.title) as part, partIndex (partIndex)}
              <span class:match={part.match}>{part.text}</span>
            {/each}
          </span>
        </button>
      {/each}
    </div>
  {/if}
  <div class="suggestion-menu-footer">
    <span class="suggestion-menu-esc">{editorMenuCopy.escHint}</span>
    <button
      class="suggestion-menu-close"
      type="button"
      aria-label={closeLabel}
      onclick={onClose}
    >
      <MenuGlyph name="close" size={16} />
    </button>
  </div>
</div>

<style>
  .suggestion-menu {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    min-width: 232px;
    max-width: calc(100vw - 16px);
    max-height: inherit;
    padding: 6px;
    border: 1px solid rgb(255 255 255 / 0.1);
    border-radius: 18px;
    background: #121317;
    box-shadow: 0 4px 24px rgb(0 0 0 / 0.35);
    animation: suggestion-menu-emerge 180ms cubic-bezier(0.16, 1, 0.3, 1);
    font-family: var(--font-sans);
  }

  :global([data-placement="sheet"]) .suggestion-menu {
    flex: 1;
    max-width: none;
    border-radius: 20px;
  }

  .suggestion-menu-list {
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .suggestion-menu-list::-webkit-scrollbar {
    display: none;
  }

  .suggestion-menu-item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 40px;
    padding: 0 14px 0 10px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: rgb(255 255 255 / 0.9);
    font-size: 0.875rem;
    text-align: left;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
  }

  .suggestion-menu-item:hover {
    background: rgb(255 255 255 / 0.06);
  }

  .suggestion-menu-item:active {
    background: rgb(255 255 255 / 0.12);
  }

  .suggestion-menu-item:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .suggestion-menu-item.highlighted {
    background: rgb(127 208 240 / 0.14);
  }

  .suggestion-menu-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 24px;
    color: rgb(255 255 255 / 0.5);
  }

  .suggestion-menu-item.highlighted .suggestion-menu-icon {
    color: var(--nk-cyan-soft);
  }

  .suggestion-menu-icon-text {
    font-size: 0.75rem;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .suggestion-menu-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .suggestion-menu-title .match {
    color: var(--nk-cyan);
  }

  .suggestion-menu-hint {
    margin: 0;
    padding: 10px 14px 6px;
    color: rgb(255 255 255 / 0.5);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: 0.04em;
  }

  .suggestion-menu-footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 4px;
    padding: 2px 2px 0 14px;
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08);
  }

  .suggestion-menu-esc {
    color: rgb(255 255 255 / 0.5);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: 0.04em;
  }

  .suggestion-menu-close {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    margin-top: 2px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: rgb(255 255 255 / 0.62);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
  }

  .suggestion-menu-close:hover {
    background: rgb(255 255 255 / 0.06);
    color: rgb(255 255 255 / 0.9);
  }

  .suggestion-menu-close:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @media (hover: none) {
    .suggestion-menu-item {
      min-height: 44px;
    }

    .suggestion-menu-esc {
      display: none;
    }

    .suggestion-menu-footer {
      justify-content: flex-end;
    }

    .suggestion-menu-close {
      width: 44px;
      height: 44px;
      margin-top: 0;
    }
  }

  @keyframes suggestion-menu-emerge {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .suggestion-menu {
      animation: none;
    }
  }
</style>
